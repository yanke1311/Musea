use crate::{
    error::Error,
    input::is_bvid,
    search::{Item, cover_url, format_duration},
    source,
};
use reqwest::Client;
use serde::Deserialize;
use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::task::JoinSet;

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

pub async fn fetch(client: &Client, seed: &str) -> Result<Vec<Item>, Error> {
    if seed.is_empty() {
        return refresh_picks(client).await;
    }
    let body = fetch_related(client, seed).await?;
    Ok(parse(&body, seed)?.into_iter().take(9).map(into_item).collect())
}

async fn fetch_related(client: &Client, seed: &str) -> Result<String, Error> {
    if !is_bvid(seed) {
        return Err(Error::InvalidInput);
    }
    client
        .get(format!("{}/x/web-interface/archive/related", source::API))
        .query(&[("bvid", seed)])
        .header(reqwest::header::REFERER, source::REFERER)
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

async fn refresh_picks(client: &Client) -> Result<Vec<Item>, Error> {
    let catalog = catalog();
    let catalog_len = catalog.len();
    let mut sources = HashSet::new();
    let mut days_seeds: Vec<_> = catalog.iter()
        .filter(|entry| sources.insert(entry.owner.mid))
        .map(|entry| (entry.owner.mid, entry.bvid.clone()))
        .collect();
    let days = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() / 86_400;
    let offset = days as usize % days_seeds.len();
    days_seeds.rotate_left(offset);
    let mut pending = JoinSet::new();
    for (position, (mid, seed)) in days_seeds.into_iter().take(4).enumerate() {
        let client = client.clone();
        pending.spawn(async move {
            let body = fetch_related(&client, &seed).await.ok()?;
            let rows = parse(&body, &seed).ok()?;
            Some((position, mid, rows))
        });
    }
    let mut batches = Vec::new();
    while let Some(result) = pending.join_next().await {
        if let Ok(Some(batch)) = result {
            batches.push(batch);
        }
    }
    batches.sort_by_key(|(position, _, _)| *position);
    let mut picks = catalog;
    for (_, mid, rows) in batches {
        if let Some(row) = rows.into_iter().find(|row| is_new_pick(row, mid, &picks)) {
            picks.push(row);
        }
    }
    if picks.len() == catalog_len {
        return Err(Error::Network("暂未发现可加入的精选，已保留原片单".into()));
    }
    Ok(picks.into_iter().map(into_item).collect())
}

fn is_new_pick(row: &Video, mid: u64, picks: &[Video]) -> bool {
    row.owner.mid == mid && !cover_url(&row.pic).is_empty()
        && !picks.iter().any(|entry| entry.bvid == row.bvid)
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
}
