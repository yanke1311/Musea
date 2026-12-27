use crate::{
    error::Error,
    input::is_bvid,
    search::{Item, cover_url, format_duration},
    source,
};
use reqwest::{header::HeaderValue, Client};
use serde::Deserialize;
use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::task::JoinSet;

mod online_picks;
pub(crate) use online_picks::is_performance;

#[derive(Deserialize)]
struct Envelope {
    code: i32,
    #[serde(default)]
    message: String,
    data: Option<Rows>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Rows {
    Ranking { list: Vec<serde_json::Value> },
    Related(Vec<serde_json::Value>),
}

#[derive(Deserialize)]
struct Video {
    bvid: String,
    title: String,
    pic: String,
    #[serde(default)]
    tname: String,
    duration: u64,
    owner: Owner,
}

#[derive(Deserialize)]
struct Owner {
    name: String,
    #[serde(default)]
    mid: u64,
}

pub async fn fetch(client: &Client, cookie: Option<&HeaderValue>, seed: &str) -> Result<Vec<Item>, Error> {
    if seed.is_empty() {
        return refresh_picks(client, cookie).await;
    }
    let body = fetch_related(client, cookie, seed).await?;
    Ok(parse(&body, seed)?.into_iter().take(9).map(into_item).collect())
}

/// 登录态注入：带 SESSDATA 的请求走 B 站登录配额，比裸流量更少触发风控（-352）。
/// 只读会话 Cookie 值，不涉及 keyring 存储逻辑。
fn with_cookie(request: reqwest::RequestBuilder, cookie: Option<&HeaderValue>) -> reqwest::RequestBuilder {
    match cookie {
        Some(value) => request.header(reqwest::header::COOKIE, value.clone()),
        None => request,
    }
}

async fn fetch_related(client: &Client, cookie: Option<&HeaderValue>, seed: &str) -> Result<String, Error> {
    if !is_bvid(seed) {
        return Err(Error::InvalidInput);
    }
    with_cookie(
        client
            .get(format!("{}/x/web-interface/archive/related", source::API))
            .query(&[("bvid", seed)])
            .header(reqwest::header::REFERER, source::REFERER),
        cookie,
    )
    .send()
    .await
    .and_then(reqwest::Response::error_for_status)
    .map_err(|e| Error::Network(e.without_url().to_string()))?
    .text()
    .await
    .map_err(|e| Error::Network(e.without_url().to_string()))
}

fn catalog() -> Vec<Video> {
    serde_json::from_str(include_str!("music_picks.json")).expect("bundled music catalog")
}

pub fn starter_picks() -> Vec<Item> {
    catalog().into_iter().map(into_item).collect()
}

fn into_item(row: Video) -> Item {
    Item {
        bvid: row.bvid,
        title: row.title,
        author: row.owner.name,
        cover: cover_url(&row.pic),
        duration: format_duration(row.duration),
    }
}

#[derive(Deserialize)]
pub(crate) struct LiveQuery {
    pub songs: Vec<LiveSeed>,
    pub round: usize,
}

#[derive(Deserialize)]
pub(crate) struct LiveSeed {
    pub artist: String,
    pub title: String,
}

impl LiveQuery {
    pub(crate) fn parse(key: &str) -> Result<Self, Error> {
        let mut query: Self = serde_json::from_str(key).map_err(|_| Error::InvalidInput)?;
        query.songs.retain(|s| !s.artist.trim().is_empty() && s.artist.chars().count() <= 70);
        query.songs.truncate(6);
        Ok(query)
    }
}

pub(crate) async fn live_for_artists(key: &str) -> Result<Vec<Item>, Error> {
    let query = LiveQuery::parse(key)?;
    if online_picks::search_paused() { return Err(Error::Network("B 站现场搜索暂不可用".into())); }
    let client = crate::search::client()?;
    let mut ready = false;
    let mut groups = Vec::new();
    // 新的搜索词总从第一页开始。先找日推曲目的现场版本，再补歌手其他现场。
    let mut searches = Vec::new();
    for seed in &query.songs {
        let song = seed.title.split(['(', '（', '【']).next().unwrap_or_default().trim();
        if !song.is_empty() {
            searches.push((format!("{} {} 现场", seed.artist, song), seed.artist.as_str()));
        }
    }
    for seed in &query.songs {
        searches.push((format!("{} 演唱会 live", seed.artist), seed.artist.as_str()));
    }
    let topics = ["乐队 音乐节", "华语演唱会", "粤语 演唱会", "爵士 音乐会", "日语 live", "民谣 现场"];
    for i in 0..topics.len() {
        searches.push((topics[(query.round % topics.len() + i) % topics.len()].into(), ""));
    }
    let mut seen = HashSet::new();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(6);
    for (keyword, artist) in searches.into_iter().take(6) {
        if online_picks::search_paused() { break; }
        let keyword: String = keyword.chars().take(100).collect();
        let search = crate::search::fetch(&client, &mut ready, &keyword, 1);
        let Ok(result) = tokio::time::timeout_at(deadline, search).await else { break };
        if online_picks::back_off(&result) { break; }
        if let Ok(page) = result {
            let rows = page.items.into_iter()
                .filter(|r| !r.cover.is_empty() && online_picks::is_performance(&r.title, artist) && seen.insert(r.bvid.clone()))
                .take(6).collect::<Vec<_>>();
            groups.push(rows.into_iter());
        }
        if seen.len() >= 24 { break; }
        tokio::time::sleep(std::time::Duration::from_millis(350)).await;
    }
    if groups.is_empty() { return Err(Error::Network("B 站现场搜索暂不可用".into())); }
    let mut rows = Vec::new();
    for _ in 0..6 {
        rows.extend(groups.iter_mut().filter_map(Iterator::next));
    }
    Ok(rows)
}

async fn refresh_picks(client: &Client, cookie: Option<&HeaderValue>) -> Result<Vec<Item>, Error> {
    static REFRESHES: AtomicUsize = AtomicUsize::new(0);
    let round = REFRESHES.fetch_add(1, Ordering::Relaxed);
    let (bilibili, external) = tokio::join!(
        refresh_bilibili(client, cookie, round),
        online_picks::discover(client, cookie, round)
    );
    if external.is_empty() && bilibili.is_err() {
        return bilibili;
    }
    // 在线发现在前、内置片单垫底：调用方按返回顺序取头部时，先看到的是新发现的内容。
    Ok(online_first(external, bilibili.unwrap_or_else(|_| starter_picks())))
}

/// 先放在线发现，再放其余（已含内置片单），按 bvid 去重且保持各自内部顺序。
fn online_first(online: Vec<Item>, rest: Vec<Item>) -> Vec<Item> {
    let mut ids = HashSet::new();
    online
        .into_iter()
        .chain(rest)
        .filter(|row| ids.insert(row.bvid.clone()))
        .collect()
}

async fn refresh_bilibili(client: &Client, cookie: Option<&HeaderValue>, round: usize) -> Result<Vec<Item>, Error> {
    let catalog = catalog();
    let mut sources = HashSet::new();
    let mut days_seeds: Vec<_> = catalog.iter()
        .filter(|entry| sources.insert(entry.owner.mid))
        .map(|entry| (entry.owner.mid, entry.bvid.clone()))
        .collect();
    let days = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() / 86_400;
    let offset = (days as usize).wrapping_add(round.wrapping_mul(4)) % days_seeds.len();
    days_seeds.rotate_left(offset);
    let cookie = cookie.cloned();
    let mut pending = JoinSet::new();
    let bundled: HashSet<_> = catalog.iter().map(|row| row.bvid.clone()).collect();
    for (position, (mid, seed)) in days_seeds.into_iter().take(4).enumerate() {
        let client = client.clone();
        let cookie = cookie.clone();
        let bundled = bundled.clone();
        pending.spawn(async move {
            let body = fetch_related(&client, cookie.as_ref(), &seed).await.ok()?;
            let rows = parse(&body, &seed).ok()?;
            for row in rows.into_iter().filter(|row| {
                row.owner.mid == mid && !cover_url(&row.pic).is_empty() && !bundled.contains(&row.bvid)
            }).take(2) {
                if online_picks::verify_bilibili(&client, cookie.as_ref(), &row.bvid).await {
                    return Some((position, mid, row));
                }
            }
            None
        });
    }
    let mut batches = Vec::new();
    while let Some(result) = pending.join_next().await {
        if let Ok(Some(batch)) = result {
            batches.push(batch);
        }
    }
    batches.sort_by_key(|(position, _, _)| *position);
    let mut fresh = Vec::new();
    for (_, mid, row) in batches {
        if is_new_pick(&row, mid, &fresh) {
            fresh.push(row);
        }
    }
    if fresh.is_empty() {
        return Err(Error::Network("暂未发现可加入的精选，已保留原片单".into()));
    }
    // 新发现排在内置片单之前：调用方取头部时先看到的是刚发现的内容。
    fresh.extend(catalog);
    Ok(fresh.into_iter().map(into_item).collect())
}

fn is_new_pick(row: &Video, mid: u64, picks: &[Video]) -> bool {
    row.owner.mid == mid && !cover_url(&row.pic).is_empty()
        && !picks.iter().any(|entry| entry.bvid == row.bvid)
}

/// 找艺人：精选（内置，保底）+ 热门（音乐区周榜）+ 猜你喜欢（以个人听歌为种子的相关 UP）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtistSuggestion {
    pub name: String,
    pub tag: String,
}

/// 内置精选艺人池：人工筛选保证质感，离线/接口失败时保底。
const CURATED_ARTISTS: &[(&str, &str)] = &[
    ("张敬轩", "粤语现场"), ("孙燕姿", "华语流行"), ("坂本龙一", "电影原声"), ("王菲", "华语流行"),
    ("Adele", "流行与灵魂乐"), ("方大同", "华语 R&B"), ("陈奕迅", "粤语现场"), ("宇多田光", "日语流行"),
    ("周杰伦", "华语流行"), ("Norah Jones", "爵士与流行"), ("邓紫棋", "华语现场"), ("BEYOND", "粤语摇滚"),
    ("莫文蔚", "华语流行"), ("陈绮贞", "独立民谣"), ("久石让", "电影原声"), ("林俊杰", "华语流行"),
    ("Taylor Swift", "流行与乡村"), ("张学友", "港乐现场"), ("蔡健雅", "华语创作"), ("王若琳", "爵士与流行"),
    ("五月天", "华语摇滚"), ("张国荣", "港乐经典"), ("Aimer", "日语流行"), ("李宗盛", "华语创作"),
];

pub fn starter_artists() -> Vec<ArtistSuggestion> {
    CURATED_ARTISTS
        .iter()
        .map(|(name, tag)| ArtistSuggestion { name: (*name).into(), tag: (*tag).into() })
        .collect()
}

/// 个人来源最多取 6 个，热门最多取 4 个。同一 UP 主只占一个位置。
/// 跨来源同名去重（不区分大小写），精选垫底并剔除已在个人/热门里出现的名字。
pub fn merge_artists(
    personal: Vec<String>,
    hot: Vec<String>,
    starter: Vec<ArtistSuggestion>,
) -> Vec<ArtistSuggestion> {
    let mut seen = HashSet::new();
    let mut rows = Vec::new();
    for (names, tag, quota) in [(personal, "猜你喜欢 · UP 主", 6usize), (hot, "热门 · UP 主", 4)] {
        let mut added = 0;
        for name in names {
            let key = name.to_lowercase();
            if !seen.insert(key) {
                continue;
            }
            rows.push(ArtistSuggestion { name, tag: tag.into() });
            added += 1;
            if added >= quota {
                break;
            }
        }
    }
    for suggestion in starter {
        if seen.insert(suggestion.name.to_lowercase()) {
            rows.push(suggestion);
        }
    }
    rows
}

// 艺人来源用收紧的分区白名单：parse() 的音乐白名单含「音乐综合」这个大杂烩分区，
// 会漏进非音乐内容；艺人提取时进一步剔除它。
const ARTIST_ZONES: &[&str] = &["音乐现场", "翻唱", "演奏", "原创音乐", "MV", "VOCALOID·UTAU"];

async fn fetch_ranking_artists(client: &Client, cookie: Option<&HeaderValue>) -> Result<Vec<String>, Error> {
    // ranking/v2 对裸请求有 buvid3 校验（-352）：先访问一次主站触发 Set-Cookie
    //（client 启用 cookie_store，自动保存 buvid3；登录态经 with_cookie 注入）
    client
        .get("https://www.bilibili.com/")
        .header(reqwest::header::REFERER, source::REFERER)
        .send()
        .await
        .ok();
    let body = with_cookie(
        client
            .get(format!("{}/x/web-interface/ranking/v2", source::API))
            .query(&[("rid", "3"), ("type", "all")])
            .header(reqwest::header::REFERER, source::REFERER),
        cookie,
    )
    .send()
    .await
    .and_then(reqwest::Response::error_for_status)
    .map_err(|e| Error::Network(e.without_url().to_string()))?
    .text()
    .await
    .map_err(|e| Error::Network(e.without_url().to_string()))?;
    Ok(parse(&body, "")?
        .into_iter()
        .filter(|video| ARTIST_ZONES.contains(&video.tname.as_str()))
        .map(|video| video.owner.name)
        .collect())
}

async fn fetch_related_artists(client: &Client, cookie: Option<&HeaderValue>, seed: &str) -> Result<Vec<String>, Error> {
    let body = fetch_related(client, cookie, seed).await?;
    Ok(parse(&body, seed)?
        .into_iter()
        .filter(|video| ARTIST_ZONES.contains(&video.tname.as_str()))
        .map(|video| video.owner.name)
        .collect())
}

/// Fetch both sources independently. The desktop keeps cached rows for a missing source.
pub async fn discover_artists(
    client: &Client,
    cookie: Option<&HeaderValue>,
    seeds: &str,
) -> Result<Vec<ArtistSuggestion>, Error> {
    let personal = async {
        let mut seen = HashSet::new();
        let mut requests = JoinSet::new();
        for (index, seed) in seeds.lines().filter(|seed| is_bvid(seed) && seen.insert(*seed)).take(3).enumerate() {
            let client = client.clone();
            let cookie = cookie.cloned();
            let seed = seed.to_owned();
            requests.spawn(async move {
                (index, fetch_related_artists(&client, cookie.as_ref(), &seed).await.unwrap_or_default())
            });
        }
        let mut batches = requests.join_all().await;
        batches.sort_by_key(|(index, _)| *index);
        let depth = batches.iter().map(|(_, names)| names.len()).max().unwrap_or(0);
        Ok((0..depth)
            .flat_map(|rank| batches.iter().filter_map(move |(_, names)| names.get(rank).cloned()))
            .collect())
    };
    let (personal, hot) = tokio::join!(personal, fetch_ranking_artists(client, cookie));
    merge_online_artists(personal, hot)
}

fn merge_online_artists(
    personal: Result<Vec<String>, Error>,
    hot: Result<Vec<String>, Error>,
) -> Result<Vec<ArtistSuggestion>, Error> {
    let personal = personal.unwrap_or_default();
    let hot = hot.unwrap_or_default();
    if personal.is_empty() && hot.is_empty() {
        return Err(Error::Network("暂时无法获取音乐 UP 主推荐".into()));
    }
    Ok(merge_artists(personal, hot, starter_artists()))
}

fn parse(body: &str, seed: &str) -> Result<Vec<Video>, Error> {
    let response: Envelope = serde_json::from_str(body)
        .map_err(|_| Error::Network("B 站返回了无法识别的发现内容".into()))?;
    if response.code == -352 {
        return Err(Error::Platform(-352, "站点暂未接受本次请求".into()));
    }
    if response.code != 0 {
        return Err(Error::Platform(response.code, response.message));
    }
    let rows = match response.data.ok_or(Error::NoData)? {
        Rows::Ranking { list } | Rows::Related(list) => list,
    };
    let mut seen = HashSet::new();
    Ok(rows
        .into_iter()
        .filter_map(|row| serde_json::from_value::<Video>(row).ok())
        .filter(|row| {
            matches!(
                row.tname.as_str(),
                "音乐现场" | "翻唱" | "演奏" | "原创音乐" | "MV" | "VOCALOID·UTAU" | "音乐综合"
            )
        })
        .filter(|row| is_bvid(&row.bvid) && row.bvid != seed && seen.insert(row.bvid.clone()))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn blocked_ranking_has_a_readable_error_and_independent_starter_picks() {
        assert!(matches!(
            parse(r#"{"code":-352,"message":"-352","data":null}"#, ""),
            Err(Error::Platform(-352, message)) if message == "站点暂未接受本次请求"
        ));
        let picks = starter_picks();
        assert!(picks.len() >= 24);
        assert!(catalog().iter().map(|row| row.owner.mid).collect::<HashSet<_>>().len() >= 10);
        assert_eq!(
            picks
                .iter()
                .map(|item| &item.bvid)
                .collect::<HashSet<_>>()
                .len(),
            picks.len()
        );
        assert!(
            picks
                .iter()
                .all(|item| is_bvid(&item.bvid) && !cover_url(&item.cover).is_empty())
        );
    }

    #[test]
    fn selects_music_and_excludes_seed_and_duplicates() {
        let row = json!({"bvid":"BV1na4y1V7so","tname":"翻唱","title":"示例","owner":{"name":"UP"},"pic":"//i0.hdslb.com/a.jpg","duration":3601});
        let mut other = row.clone();
        other["bvid"] = json!("BV1CEsM6bE2M");
        other["tname"] = json!("日常");
        let rows = json!([row.clone(), other, row]);
        let ranking = parse(&json!({"code":0,"data":{"list":rows}}).to_string(), "").unwrap();
        assert_eq!(ranking.len(), 1);
        assert_eq!(ranking[0].duration, 3601);
        assert!(
            parse(&json!({"code":0,"data":rows}).to_string(), "BV1na4y1V7so")
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn fresh_picks_must_match_the_verified_uploader_and_use_a_new_video() {
        let mut row = catalog().remove(0);
        let mid = row.owner.mid;
        let picks = catalog();
        assert!(!is_new_pick(&row, mid, &picks));
        row.bvid = "BV1CEsM6bE2M".into();
        assert!(is_new_pick(&row, mid, &picks));
        assert!(!is_new_pick(&row, mid + 1, &picks));
    }

    #[test]
    fn artist_merge_deduplicates_and_respects_source_priority() {
        let starter = starter_artists();
        assert!(starter.len() >= 24);
        let merged = merge_artists(
            vec!["王心凌".into(), "王心凌".into(), "陈奕迅".into(), "新裤子".into(), "汪苏泷".into(), "多余五号".into()],
            vec!["王心凌".into(), "陶喆".into(), "新裤子".into()],
            starter,
        );
        // 个人来源：同一 UP 的多个视频只占一个坑位，去重后取满 4 个
        assert_eq!(merged[0].name, "王心凌");
        assert_eq!(merged[0].tag, "猜你喜欢 · UP 主");
        assert_eq!(merged[1].name, "陈奕迅");
        assert_eq!(merged[3].name, "汪苏泷");
        assert_eq!(merged[4].name, "多余五号");
        // 与精选重名（陈奕迅）的后续来源被剔除，精选不再重复出现
        assert!(!merged.iter().skip(4).any(|row| row.name == "陈奕迅"));
        // 热门来源排在个人之后、精选之前（王心凌/新裤子与个人重复被剔除）
        assert!(merged.iter().any(|row| row.name == "陶喆" && row.tag == "热门 · UP 主"));
        // 精选池垫底保留（陈奕迅与个人来源重复，24 个剩 23 个）
        assert!(merged.iter().any(|row| row.name == "张敬轩" && row.tag == "粤语现场"));
        assert_eq!(
            merged.iter().filter(|row| row.tag != "猜你喜欢 · UP 主" && row.tag != "热门 · UP 主").count(),
            23
        );
        assert_eq!(merged.iter().filter(|row| row.name == "陈奕迅").count(), 1);
    }

    #[test]
    #[ignore] // 需要 B 站网络，手动运行：cargo test discover_artists_live -- --ignored --nocapture
    fn discover_artists_live_smoke() {
        let client = crate::search::client().unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        // 对比实验：ranking 无 cookie vs 登录态注入
        let cookie = crate::credentials::load("bilibili")
            .ok()
            .flatten()
            .and_then(|saved| crate::bili::session_header(&saved));
        println!("cookie 注入: {}", cookie.is_some());
        let anon_rank = runtime.block_on(fetch_ranking_artists(&client, None));
        println!("无 cookie ranking: {:?}", anon_rank.as_ref().map(|names| names.len()).map_err(|e| e.to_string()));
        let logged_rank = runtime.block_on(fetch_ranking_artists(&client, cookie.as_ref()));
        println!("登录态 ranking: {:?}", logged_rank.as_ref().map(|names| names.len()).map_err(|e| e.to_string()));
        let rows = runtime
            .block_on(discover_artists(&client, cookie.as_ref(), "BV1hU4y147H8"))
            .expect("discover_artists 应成功返回合并结果");
        println!("=== discover_artists 结果 ===");
        for row in rows.iter().take(10) {
            println!("{} | {}", row.name, row.tag);
        }
        assert!(rows.iter().any(|row| row.tag == "热门 · UP 主"), "热门来源应至少有一项");
        assert!(rows.len() >= starter_artists().len());
    }

    #[test]
    fn usable_artist_sources_survive_independent_failures() {
        let failed = || Err(Error::Network("fixture offline".into()));
        let usable = || Ok(vec!["Fixture UP".into()]);
        let personal_only = merge_online_artists(usable(), failed()).expect("retain successful personal source");
        assert_eq!(personal_only[0].tag, "猜你喜欢 · UP 主");
        let ranking_only = merge_online_artists(failed(), usable()).expect("retain successful ranking source");
        assert_eq!(ranking_only[0].tag, "热门 · UP 主");
        assert_eq!(ranking_only.len(), starter_artists().len() + 1);
    }
}
