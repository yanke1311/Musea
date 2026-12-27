//! 音乐平台的视频有自己的 ID、音轨与时间轴。只保存稳定标识，不缓存授权地址。
use super::{
    Error, LoginToken, ResourceKind, Value, array, artwork, identifier, ids, json, metadata,
    network, qq_data, valid_id,
};
use crate::{ffi, provider::Resolved};
use std::collections::HashSet;

pub(super) fn valid_video(id: &str, vid: &str) -> bool {
    match id {
        ids::NETEASE => {
            vid.bytes().all(|c| c.is_ascii_digit()) && vid.parse::<u64>().is_ok_and(|v| v > 0)
        }
        ids::QQMUSIC => valid_id(vid),
        _ => false,
    }
}

fn parse(id: &str, rows: &Value) -> Vec<ffi::SearchItem> {
    let qq = id == ids::QQMUSIC;
    let mut seen = HashSet::new();
    array(rows)
        .iter()
        .filter_map(|r| {
            if qq && r["notplay"].as_i64().unwrap_or_default() != 0 {
                return None;
            }
            let vid = identifier(&r[if qq { "v_id" } else { "id" }])?;
            if !valid_video(id, &vid) {
                return None;
            }
            let title = r[if qq { "mv_name" } else { "name" }].as_str()?.trim();
            let author = r[if qq { "singer_name" } else { "artistName" }]
                .as_str()?
                .trim();
            if title.is_empty() || author.is_empty() || !seen.insert(vid.clone()) {
                return None;
            }
            let cover = artwork(
                r[if qq { "mv_pic_url" } else { "cover" }]
                    .as_str()
                    .unwrap_or_default()
                    .into(),
            );
            let seconds = r["duration"].as_u64().unwrap_or(0) / if qq { 1 } else { 1000 };
            let source_id = format!("mv:{vid}");
            Some(ffi::SearchItem {
                rank: 0,
                provider: id.into(),
                kind: ResourceKind::Video.code(),
                key: format!("{id}:{source_id}"),
                id: source_id,
                title: html_escape::decode_html_entities(title).into_owned(),
                author: html_escape::decode_html_entities(author).into_owned(),
                cover,
                duration: if seconds > 0 {
                    crate::search::format_duration(seconds)
                } else {
                    String::new()
                },
            })
        })
        .collect()
}

pub(super) async fn search(
    id: &str,
    token: &LoginToken,
    query: &str,
) -> Result<Vec<ffi::SearchItem>, Error> {
    let query = query.trim();
    if query.is_empty() || query.chars().count() > 120 {
        return Err(Error::InvalidInput);
    }
    if id == ids::QQMUSIC {
        let data = qq_data(
            token,
            "music.search.SearchCgiService",
            "DoSearchForQQMusicDesktop",
            json!({"query":query,"search_type":4,"grp":0,"num_per_page":24,"page_num":1}),
        )
        .await?;
        Ok(parse(id, &data["body"]["mv"]["list"]))
    } else {
        let result = metadata(token, "https://music.163.com/api/cloudsearch/pc")?
            .form(&[
                ("s", query),
                ("type", "1004"),
                ("offset", "0"),
                ("limit", "24"),
            ])
            .send()
            .await
            .map_err(network)?
            .json::<Value>()
            .await
            .map_err(network)?;
        if result["code"] != 200 {
            return Err(Error::Unsupported("网易云视频搜索暂不可用".into()));
        }
        Ok(parse(id, &result["result"]["mvs"]))
    }
}

pub(super) async fn live(
    id: &str,
    token: &LoginToken,
    key: &str,
) -> Result<Vec<ffi::SearchItem>, Error> {
    let query = crate::discovery::LiveQuery::parse(key)?;
    let mut terms: Vec<_> = query
        .songs
        .iter()
        .take(3)
        .map(|s| format!("{} Live", s.artist))
        .collect();
    let topics = [
        "演唱会",
        "音乐节 Live",
        "巡演现场",
        "不插电现场",
        "演唱会 Live",
        "音乐现场",
    ];
    terms.push(topics[query.round % topics.len()].to_owned());
    let mut seen = HashSet::new();
    let mut rows = Vec::new();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(6);
    for term in terms {
        let Ok(result) = tokio::time::timeout_at(deadline, search(id, token, &term)).await else {
            break;
        };
        let Ok(items) = result else { continue };
        rows.extend(
            items
                .into_iter()
                .filter(|row| {
                    !row.cover.is_empty()
                        && crate::discovery::is_performance(&row.title, "")
                        && seen.insert(row.id.clone())
                })
                .take(10),
        );
    }
    Ok(rows)
}

pub(super) async fn resolve(id: &str, token: &LoginToken, vid: &str) -> Result<Resolved, Error> {
    if !valid_video(id, vid) {
        return Err(Error::InvalidInput);
    }
    let denied = || Error::Unsupported("当前账号没有可用的视频版本".into());
    if id == ids::NETEASE {
        let result = metadata(token, "https://music.163.com/api/song/enhance/play/mv/url")?
            .form(&[("id", vid), ("r", "720")])
            .send()
            .await
            .map_err(network)?
            .json::<Value>()
            .await
            .map_err(network)?;
        let data = &result["data"];
        if result["code"] != 200
            || data["code"] != 200
            || identifier(&data["id"]).as_deref() != Some(vid)
        {
            return Err(denied());
        }
        return super::http_plan(id, data["url"].as_str().ok_or_else(denied)?, true);
    }
    let guid = (uuid::Uuid::new_v4().as_u128() % 10_000_000_000).to_string();
    let data=qq_data(token,"music.stream.MvUrlProxy","GetMvUrls",
        json!({"vids":[vid],"request_type":10003,"guid":guid,"videoformat":1,"format":264,"dolby":1,"use_new_domain":1,"use_ipv6":1})).await?;
    let mut formats: Vec<_> = array(&data[vid]["mp4"])
        .iter()
        .filter(|r| r["code"] == 0 && r["format"] == 264)
        .collect();
    formats.sort_by_key(|r| std::cmp::Reverse(r["fileSize"].as_u64().unwrap_or_default()));
    formats
        .into_iter()
        .flat_map(|r| array(&r["url"]))
        .filter_map(Value::as_str)
        .find_map(|url| super::http_plan(id, url, true).ok())
        .ok_or_else(denied)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mv_identity_is_distinct_from_song_and_denied_rows_are_skipped() {
        let qq = parse(
            ids::QQMUSIC,
            &json!([{"v_id":"a1","mv_name":"A Live","singer_name":"A","duration":123},{"v_id":"b","mv_name":"B","singer_name":"B","notplay":1}]),
        );
        assert_eq!(qq.len(), 1);
        assert_eq!(qq[0].key, "qqmusic:mv:a1");
        let ne = parse(
            ids::NETEASE,
            &json!([{"id":42,"name":"A","artistName":"B","duration":123000}]),
        );
        assert_eq!(ne[0].key, "netease:mv:42");
        assert_eq!(ne[0].duration, qq[0].duration);
        assert!(!valid_video(ids::NETEASE, "../42"));
    }
    #[test]
    fn video_hosts_are_platform_scoped() {
        let url = "https://qmv-xyy.tencentmusic.com/sample.mp4";
        assert!(super::super::http_plan(ids::QQMUSIC, url, true).is_ok());
        assert!(super::super::http_plan(ids::NETEASE, url, true).is_err());
        assert!(
            super::super::http_plan(
                ids::NETEASE,
                "https://foo.vod.126.net.other.org/a.mp4",
                true
            )
            .is_err()
        );
        assert!(
            super::super::http_plan(ids::NETEASE, "http://foo.vod.126.net/a.mp4", true).is_ok()
        );
    }
}
