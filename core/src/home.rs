//! 首页的纯选择逻辑。两端只负责准备候选、发起请求和持久化已展示批次。
//! 输入输出复用首页缓存中的行，不把图片路径或界面扩展字段来回重建。
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn field<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}
fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
fn artist(v: &Value) -> &str {
    field(v, "author").split(" / ").next().unwrap_or("").trim()
}
fn id(row: &Value) -> &str {
    let bv = field(row, "bvid");
    if bv.is_empty() { field(row, "key") } else { bv }
}

pub fn select_feed(request: &str) -> String {
    let Ok(v) = serde_json::from_str::<Value>(request) else {
        return "{}".into();
    };
    let selected = match field(&v, "kind") {
        "live" => live(&v),
        "daily" | "recommend" | "artists" => mix(&v),
        _ => return "{}".into(),
    };
    selected.to_string()
}

fn mix(v: &Value) -> Value {
    let groups = list(&v["groups"]);
    let kind = field(v, "kind");
    let mut seen = HashSet::new();
    let mut rows = Vec::new();
    let mut hot = Vec::new();
    for i in 0..groups.iter().map(|g| list(g).len()).max().unwrap_or(0) {
        for row in groups.iter().filter_map(|g| list(g).get(i)) {
            let title = field(row, "title");
            if title.is_empty() {
                continue;
            }
            if kind == "artists" && field(row, "author") != "推荐艺人" {
                hot.push(row);
                continue;
            }
            if kind == "recommend"
                && matches!(norm(title).as_str(), "每日30首" | "今日私享" | "每日推荐")
            {
                continue;
            }
            let key = if kind == "artists" {
                norm(title)
            } else {
                format!("{}:{}", field(row, "provider"), field(row, "id"))
            };
            if seen.insert(key) {
                rows.push(row.clone())
            }
        }
    }
    if kind == "artists" {
        for row in list(&v["daily"]) {
            let name = artist(row);
            if rows.len() < 18 && !name.is_empty() && seen.insert(norm(name)) {
                rows.push(json!({"provider":row["provider"],"title":name,"author":"推荐艺人","cover":"","kind":2}));
            }
        }
        for row in hot {
            if seen.insert(norm(field(row, "title"))) {
                rows.push(row.clone())
            }
        }
        let full = v["full"] == true;
        for up in list(&v["ups"])
            .iter()
            .filter(|r| field(r, "tag").contains("UP 主"))
            .take(if full { 6 } else { 1 })
        {
            let name = field(up, "name");
            if !name.is_empty() && seen.insert(norm(name)) {
                let index = if full {
                    rows.len()
                } else {
                    rows.len()
                        .min(v["columns"].as_u64().unwrap_or(6).saturating_sub(1) as usize)
                };
                rows.insert(index,json!({"provider":"bilibili","title":name,"author":"音乐 UP 主","cover":"","kind":5}));
            }
        }
    }
    json!({"rows":rows})
}

struct Candidate<'a> {
    row: &'a Value,
    id: &'a str,
    singer: String,
    title: String,
    song: String,
    cover: &'a str,
    uploader: String,
    group: usize,
}
fn identify<'a>(row: &'a Value, names: &[String], group: usize) -> Candidate<'a> {
    let raw = field(row, "title");
    let text = norm(raw);
    let bili = !field(row, "bvid").is_empty();
    let singer = if bili {
        names
            .iter()
            .find(|n| text.contains(n.as_str()))
            .cloned()
            .unwrap_or_else(|| {
                let mut head = raw.trim();
                while head.starts_with(['【', '[']) {
                    let Some((_, rest)) = head.split_once(['】', ']']) else {
                        break;
                    };
                    head = rest.trim_start();
                }
                let prefix = head
                    .split(['《', '「', '『', '【', '|', '｜', ':', '：', '·', '—', '-'])
                    .next()
                    .unwrap_or("");
                if prefix.chars().count() <= 14 {
                    norm(prefix)
                } else {
                    String::new()
                }
            })
    } else {
        norm(artist(row))
    };
    let track = if bili {
        raw.split_once(['《', '「', '『'])
            .and_then(|(_, rest)| rest.split_once(['》', '」', '』']))
            .map(|(t, _)| t)
    } else {
        let lower = raw.to_ascii_lowercase();
        let end = ["(live", "（live", "[live", " live", "【live"]
            .iter()
            .filter_map(|marker| lower.find(marker))
            .min()
            .unwrap_or(raw.len());
        Some(&raw[..end])
    };
    let title = track.map(norm).filter(|t| !t.is_empty()).unwrap_or(text);
    let song = if singer.is_empty() || track.is_none() {
        title.clone()
    } else {
        format!("{singer}/{title}")
    };
    let cover = row["originalCover"]
        .as_str()
        .unwrap_or(field(row, "cover"))
        .split('?')
        .next()
        .unwrap_or("");
    let group = if group == 5 {
        5
    } else if !bili {
        if field(row, "id").starts_with("mv:") {
            4
        } else {
            3
        }
    } else if group == 1 {
        1
    } else if names.contains(&singer) {
        0
    } else {
        2
    };
    Candidate {
        row,
        id: id(row),
        singer,
        title,
        song,
        cover,
        uploader: if bili {
            norm(field(row, "author"))
        } else {
            String::new()
        },
        group,
    }
}

fn live(v: &Value) -> Value {
    let full = v["full"] == true;
    let (size, target, section, other) = if full {
        (12, 10, "live", "home")
    } else {
        (4, 3, "home", "live")
    };
    let names: Vec<_> = list(&v["daily"])
        .iter()
        .map(|r| norm(artist(r)))
        .filter(|s| !s.is_empty())
        .collect();
    let mut history = v["history"].clone();
    if !history.is_object() {
        history = json!({});
    }
    let previous = list(&history[section]);
    let bundled: HashSet<_> = list(&v["bundled"]).iter().map(id).collect();
    let light = v["mode"] == "light"
        && !previous
            .first()
            .is_some_and(|b| list(b).iter().any(|r| bundled.contains(field(r, "id"))));
    let mut blocked = HashSet::new();
    let mut songs = HashSet::new();
    for (i, batch) in previous.iter().take(5).enumerate() {
        for key in list(batch) {
            blocked.insert(field(key, "id"));
            if i < 3 {
                songs.insert(field(key, "song").to_owned());
            }
        }
    }
    if let Some(batch) = list(&history[other]).first() {
        for r in list(batch) {
            blocked.insert(field(r, "id"));
        }
    }
    let mut pool = Vec::new();
    let mut seen = HashSet::new();
    for (group, rows) in [(0, "pool"), (1, "discovery"), (5, "bundled")] {
        for r in list(&v[rows]) {
            if id(r).is_empty()
                || field(r, "title").is_empty()
                || blocked.contains(id(r))
                || (group != 5 && bundled.contains(id(r)))
            {
                continue;
            }
            if !field(r, "bvid").is_empty()
                && !crate::discovery::is_performance(field(r, "title"), "")
            {
                continue;
            }
            if seen.insert(id(r)) {
                pool.push(identify(r, &names, group))
            }
        }
    }
    let mut artists = HashMap::<&str, usize>::new();
    let mut authors = HashSet::new();
    let mut covers = HashSet::new();
    let mut titles = HashSet::new();
    let mut rows = Vec::new();
    let mut batch = Vec::new();
    let mut videos = 0;
    let mut last = "";
    for slot in 0..size {
        let first = [0, 1, 0, 2][slot % 4];
        let best = pool
            .iter()
            .filter(|r| {
                !blocked.contains(r.id)
                    && !songs.contains(&r.song)
                    && !titles.contains(&r.title)
                    && !authors.contains(&r.uploader)
                    && artists.get(r.singer.as_str()).copied().unwrap_or(0) < 2
                    && (r.group != 5 || (slot == 2 && (light || v["mode"] == "fallback")))
                    && (!covers.contains(r.cover) || (v["relax"] == true && r.group == 3))
            })
            .min_by_key(|r| {
                let audio = r.group == 3;
                let priority = if r.group == 5 {
                    if light { 0 } else { 5 }
                } else if covers.contains(r.cover) {
                    6
                } else if audio == (videos >= target) {
                    1
                } else {
                    2
                };
                (
                    priority,
                    artists.contains_key(r.singer.as_str()),
                    r.group != first,
                    !matches!(r.group, 4 | 0),
                    field(r.row, "provider") == last,
                    !names.contains(&r.singer),
                )
            });
        let Some(r) = best else { break };
        blocked.insert(r.id);
        songs.insert(r.song.clone());
        titles.insert(r.title.clone());
        if !r.singer.is_empty() {
            *artists.entry(&r.singer).or_default() += 1;
        }
        if !r.uploader.is_empty() {
            authors.insert(&r.uploader);
        }
        if !r.cover.is_empty() {
            covers.insert(r.cover);
        }
        last = field(r.row, "provider");
        if r.group != 3 {
            videos += 1
        }
        rows.push(r.row);
        batch.push(json!({"id":r.id,"song":r.song}));
    }
    if !rows.is_empty() {
        let mut batches = previous.iter().take(4).cloned().collect::<Vec<_>>();
        batches.insert(0, Value::Array(batch));
        history[section] = Value::Array(batches);
        history["round"] = v["round"].clone();
    }
    json!({"rows":rows,"history":history,"videos":videos})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mixed_sources_keep_order_skip_daily_cards_and_deduplicate_artists() {
        let groups = json!([
            [{"provider":"qqmusic","id":"a","title":"每日30首"},{"provider":"qqmusic","id":"b","title":"甲"}],
            [{"provider":"netease","id":"a","title":"乙"},{"provider":"netease","id":"c","title":"丙"}]
        ]);
        let reply = mix(&json!({"kind":"recommend","groups":groups}));
        assert_eq!(
            list(&reply["rows"])
                .iter()
                .map(|r| field(r, "title"))
                .collect::<Vec<_>>(),
            ["乙", "甲", "丙"]
        );
        let people = mix(
            &json!({"kind":"artists","groups":[[{"title":"A","author":"热门艺人"}],
            [{"title":"a","author":"推荐艺人","cover":"pic"}]],"ups":[{"name":"C","tag":"热门 · UP 主"}]}),
        );
        assert_eq!(list(&people["rows"]).len(), 2);
        assert_eq!(people["rows"][0]["cover"], "pic");
    }

    #[test]
    fn curated_only_occupies_third_slot_and_never_two_rounds_in_a_row() {
        let pool:Vec<_>=(1..30).map(|i|json!({"bvid":format!("BV{i}"),"title":format!("歌手{i}《曲目{i}》现场"),"author":format!("UP{i}")})).collect();
        let mut request = json!({"mode":"light","pool":pool,"bundled":[
            {"bvid":"x","title":"特别现场","author":"编辑甲"},{"bvid":"y","title":"第二现场","author":"编辑乙"}]});
        let result = live(&request);
        assert_eq!(result["rows"][2]["bvid"], "x");
        request["history"] = result["history"].clone();
        let second = live(&request);
        assert!(
            list(&second["rows"])
                .iter()
                .all(|r| id(r).starts_with("BV"))
        );
        request["mode"] = json!("off");
        request["history"] = json!({});
        assert!(
            list(&live(&request)["rows"])
                .iter()
                .all(|r| id(r).starts_with("BV"))
        );
    }

    #[test]
    fn same_song_and_same_uploader_are_excluded_across_providers() {
        let mut request = json!({"full":true,"daily":[{"author":"甲"}],"discovery":[
            {"bvid":"BV1","author":"up","title":"甲《示例》现场"},
            {"bvid":"BV2","author":"up","title":"乙《另一首》演唱会"}],
            "pool":[{"provider":"netease","key":"netease:1","author":"甲","title":"示例 (Live)"}]});
        let page = live(&request);
        assert_eq!(list(&page["rows"]).len(), 1);
        request["history"] = page["history"].clone();
        let next = live(&request);
        assert_eq!(list(&next["rows"]).len(), 1);
        assert_eq!(next["rows"][0]["bvid"], "BV2");
    }

    #[test]
    fn excludes_five_rounds_and_prefers_video() {
        let mut input = json!({"full":true,"history":{},"mode":"off","pool":[]});
        for n in 0..110 {
            let p = if n % 2 == 0 { "qqmusic" } else { "netease" };
            let key = if n < 85 {
                format!("mv:{n}")
            } else {
                n.to_string()
            };
            input["pool"].as_array_mut().unwrap().push(json!({"id":key,"key":format!("{p}:{key}"),"title":format!("Track{n} (Live)"),"author":format!("Artist{n}"),"provider":p}));
        }
        let mut ids = HashSet::new();
        for _ in 0..6 {
            let page = live(&input);
            assert_eq!(page["videos"], 10);
            assert_eq!(list(&page["rows"]).len(), 12);
            for r in list(&page["rows"]) {
                assert!(ids.insert(id(r).to_string()))
            }
            input["history"] = page["history"].clone();
        }
    }
    #[test]
    fn native_audio_only_and_failed_refresh() {
        let mut input = json!({"full":true,"pool":[]});
        for n in 0..16 {
            for p in ["netease", "qqmusic"] {
                input["pool"].as_array_mut().unwrap().push(json!({"key":format!("{p}:{n}"),"provider":p,"title":format!("曲目{n} (Live)"),"author":format!("歌手{n}"),"cover":format!("cover{n}")}));
            }
        }
        let a = live(&input);
        assert_eq!(list(&a["rows"]).len(), 12);
        assert_eq!(
            list(&a["rows"])
                .iter()
                .filter(|r| r["provider"] == "netease")
                .count(),
            6
        );
        input["history"] = a["history"].clone();
        assert_eq!(list(&live(&input)["rows"]).len(), 4);
    }
}
