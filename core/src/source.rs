//! 来源解析：B 站详情 / 访客 DASH 音轨。
//! JSON 解析为纯函数，可用固定样本测试；网络层单独封装，便于脱离真实站点回归。

use crate::error::Error;
use reqwest::{Client, Url};
use serde::Deserialize;
use std::time::Duration;

pub const API: &str = "https://api.bilibili.com";
pub const REFERER: &str = "https://www.bilibili.com/";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackMeta {
    pub title: String,
    pub artist: String,
    pub cover: String,
    pub pages: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartInfo {
    pub cid: u64,
    pub name: String,
    pub duration_secs: u32,
}

#[derive(Deserialize)]
struct Envelope<T> {
    code: i32,
    #[serde(default)]
    message: String,
    data: Option<T>,
}

#[derive(Deserialize)]
struct ViewData {
    title: String,
    pic: String,
    owner: Owner,
    pages: Vec<Page>,
}
#[derive(Deserialize)]
struct Owner { name: String }
#[derive(Deserialize)]
struct Page {
    cid: u64,
    part: String,
    duration: Option<u32>,
}

#[derive(Deserialize)]
struct PlayData { dash: Option<Dash> }
#[derive(Deserialize)]
struct Dash { audio: Option<Vec<Audio>> }
#[derive(Deserialize)]
struct Audio {
    bandwidth: u64,
    // B 站 playurl 新版会同时返回 baseUrl 与 base_url，两个键都声明为可选，
    // 避免 serde 因 alias 撞键而报 duplicate field。
    base_url: Option<String>,
    #[serde(rename = "baseUrl")]
    base_url_camel: Option<String>,
}

impl Audio {
    /// 优先 snake_case，其次 camelCase；空值视为无音轨。
    fn url(&self) -> Option<&str> {
        self.base_url
            .as_deref()
            .filter(|s| !s.is_empty())
            .or_else(|| self.base_url_camel.as_deref().filter(|s| !s.is_empty()))
    }
}

/// 把 B 站详情 JSON 解析为元数据与分 P 列表；平台错误码、空数据分别映射。
pub fn parse_view(json: &str) -> Result<(TrackMeta, Vec<PartInfo>), Error> {
    let envelope: Envelope<ViewData> = serde_json::from_str(json).map_err(|e| Error::Internal(e.to_string()))?;
    if envelope.code != 0 {
        return Err(Error::Platform(envelope.code, envelope.message));
    }
    let data = envelope.data.ok_or(Error::NoData)?;
    let pages: Vec<PartInfo> = data.pages.into_iter().map(|page| PartInfo {
        cid: page.cid, name: page.part, duration_secs: page.duration.unwrap_or_default(),
    }).collect();
    let meta = TrackMeta {
        title: data.title,
        artist: data.owner.name,
        cover: data.pic,
        pages: pages.len(),
    };
    Ok((meta, pages))
}

/// 把 playurl JSON 解析为可用的音轨 URL 列表（仅 HTTPS 且域名在白名单内），按带宽升序。
/// 低清晰度音源往往更稳定：访客从高带宽轨道起步容易因 mcdn 节点限速而缓冲失败，
/// 因此按带宽降序保留全部候选，由调用方优先取最低带宽（`next_back` 反转为 `next`）。
pub fn parse_audio(json: &str) -> Result<Vec<(u64, Url)>, Error> {
    let envelope: Envelope<PlayData> = serde_json::from_str(json).map_err(|e| Error::Internal(e.to_string()))?;
    if envelope.code != 0 {
        return Err(Error::Platform(envelope.code, envelope.message));
    }
    let data = envelope.data.ok_or(Error::NoData)?;
    let mut tracks: Vec<(u64, Url)> = data
        .dash
        .and_then(|d| d.audio)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|a| a.url().and_then(|s| Url::parse(s).ok()).filter(|u| allowed_media(u)).map(|u| (a.bandwidth, u)))
        .collect();
    tracks.sort_by_key(|(b, _)| *b);
    Ok(tracks)
}

pub fn allowed_media(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port_or_known_default() == Some(443) && url.username().is_empty() && url.password().is_none()
        && url.host_str().is_some_and(|host| {
            ["bilivideo.com", "bilivideo.cn"].iter().any(|domain| {
                host == *domain || host.strip_suffix(domain).is_some_and(|prefix| prefix.ends_with('.'))
            })
        })
}

/// Android can decode a standalone DASH video track alongside the existing audio clock.
pub fn select_dash_video(data: &serde_json::Value) -> Result<Vec<Url>, Error> {
    data["dash"]["video"].as_array().ok_or(Error::NoVideo)?
        .iter()
        .filter(|item| item["codecs"].as_str().is_some_and(|codec| codec.starts_with("avc1")))
        .filter_map(|item| {
            let height = item["height"].as_u64()?;
            let primary = item["baseUrl"].as_str().or_else(|| item["base_url"].as_str());
            let backups = item["backupUrl"].as_array().or_else(|| item["backup_url"].as_array());
            // Prefer regular CDN hosts over peer nodes, retaining the latter as a last resort.
            let mut urls: Vec<_> = primary.into_iter()
                .chain(backups.into_iter().flatten().filter_map(|v| v.as_str()))
                .filter_map(|raw| Url::parse(raw).ok())
                .filter(allowed_media)
                .collect();
            urls.sort_by_key(|url| url.host_str().is_some_and(|host| host.contains("mcdn")));
            urls.dedup();
            (!urls.is_empty()).then_some((height.abs_diff(480), urls))
        })
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, url)| url)
        .ok_or(Error::NoVideo)
}

pub fn select_video(data: &serde_json::Value) -> Result<Url, Error> {
    let parts = data["durl"].as_array().ok_or(Error::NoVideo)?;
    // 只播放覆盖整个分 P 的 MP4；多段资源的单段时间轴无法跟随音频。
    if parts.len() != 1 || !data["format"].as_str().is_some_and(|format| format.contains("mp4")) {
        return Err(Error::NoVideo);
    }
    let asset = &parts[0];
    asset["url"].as_str().into_iter()
        .chain(asset["backup_url"].as_array().into_iter().flatten().filter_map(|url| url.as_str()))
        .filter_map(|raw| Url::parse(raw).ok())
        .find(allowed_media)
        .ok_or(Error::NoVideo)
}

pub fn pick_part(parts: &[PartInfo], part: usize) -> Result<&PartInfo, Error> {
    if part == 0 { return Err(Error::NoPart); }
    parts.get(part - 1).ok_or(Error::NoPart)
}

pub fn make_client() -> Result<Client, Error> {
    Client::builder()
        .user_agent("Mozilla/5.0 Musea/0.1")
        // mcdn 节点偶尔限速到 ~140KB/s；连接和读超时给足余量，避免瞬时不稳被判失败。
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| Error::Internal(e.to_string()))
}

/// 由具体注入的 `get` 函数驱动详情查询，便于用固定 JSON 测网络层。
pub fn fetch_view<F>(get: F, bvid: &str) -> Result<(TrackMeta, Vec<PartInfo>), Error>
where
    F: FnOnce(&str, &[(&str, &str)]) -> Result<String, Error>,
{
    let body = get("/x/web-interface/view", &[("bvid", bvid)])?;
    parse_view(&body)
}

pub fn fetch_audio<F>(get: F, bvid: &str, cid: u64) -> Result<Url, Error>
where
    F: FnOnce(&str, &[(&str, &str)]) -> Result<String, Error>,
{
    let body = get(
        "/x/player/playurl",
        &[("bvid", bvid), ("cid", &cid.to_string()), ("fnval", "16")],
    )?;
    parse_audio(&body)?
        .into_iter()
        .next()
        .map(|(_, url)| url)
        .ok_or(Error::NoAudio)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW_OK: &str = r#"{"code":0,"message":"0","data":{"title":"测试曲","pic":"https://i0.hdslb.com/cover.jpg","owner":{"name":"UP主"},"pages":[{"cid":111,"part":"P1","duration":274},{"cid":222,"part":"P2"}]}}"#;
    const VIEW_ERR: &str = r#"{"code":-404,"message":"啥也没有","data":null}"#;
    const VIEW_NULL: &str = r#"{"code":0,"message":"0","data":null}"#;
    const PLAY_OK: &str = r#"{"code":0,"message":"0","data":{"dash":{"audio":[{"bandwidth":65536,"baseUrl":"https://upos-sz-mirrorali.bilivideo.com/low.m4s"},{"bandwidth":131072,"baseUrl":"https://cdn.bilivideo.cn/high.m4s"}]}}}"#;
    const PLAY_EMPTY: &str = r#"{"code":0,"message":"0","data":{"dash":{"audio":[]}}}"#;
    const PLAY_ERR: &str = r#"{"code":-403,"message":"访问权限不足","data":null}"#;

    #[test]
    fn parses_view_and_parts() {
        let (meta, parts) = parse_view(VIEW_OK).unwrap();
        assert_eq!(meta.title, "测试曲");
        assert_eq!(meta.artist, "UP主");
        assert_eq!(meta.pages, 2);
        assert_eq!(pick_part(&parts, 2).unwrap().cid, 222);
        assert_eq!(pick_part(&parts, 1).unwrap().name, "P1");
        assert_eq!(parts[0].duration_secs, 274);
        assert_eq!(parts[1].duration_secs, 0);
        assert_eq!(pick_part(&parts, 3), Err(Error::NoPart));
    }

    #[test]
    fn maps_platform_and_null_data() {
        assert_eq!(parse_view(VIEW_ERR), Err(Error::Platform(-404, "啥也没有".into())));
        assert_eq!(parse_view(VIEW_NULL), Err(Error::NoData));
    }

    #[test]
    fn selects_lowest_bandwidth_https_audio() {
        let tracks = parse_audio(PLAY_OK).unwrap();
        assert_eq!(tracks.len(), 2);
        let best = fetch_audio(|_path, _| Ok(PLAY_OK.into()), "BV1", 1).unwrap();
        assert_eq!(best.host_str(), Some("upos-sz-mirrorali.bilivideo.com"));
    }

    #[test]
    fn maps_empty_and_error_audio() {
        assert_eq!(fetch_audio(|_, _| Ok(PLAY_EMPTY.into()), "BV1", 1), Err(Error::NoAudio));
        assert_eq!(fetch_audio(|_, _| Ok(PLAY_ERR.into()), "BV1", 1), Err(Error::Platform(-403, "访问权限不足".into())));
    }

    #[test]
    fn dash_preview_uses_supported_track_on_allowed_host() {
        let data = serde_json::json!({"dash":{"video":[
            {"height":480,"codecs":"avc1","baseUrl":"https://invalid.test/a"},
            {"height":480,"codecs":"av01","baseUrl":"https://cdn.bilivideo.com/b"},
            {"height":360,"codecs":"avc1.4","base_url":"https://mcdn.bilivideo.com/a",
                "backup_url":["https://invalid.test/b", "https://cdn.bilivideo.com/c"]}
        ]}});
        assert_eq!(select_dash_video(&data).unwrap()[0].path(), "/c");
        assert!(select_dash_video(&serde_json::json!({})).is_err());
    }

    #[test]
    fn rejects_non_allowlisted_media() {
        let json = r#"{"code":0,"data":{"dash":{"audio":[{"bandwidth":1,"baseUrl":"https://evil.example/a.m4s"}]}}}"#;
        assert_eq!(parse_audio(json).unwrap().len(), 0);
    }

    #[test]
    fn preview_requires_one_mp4_on_an_allowlisted_cdn() {
        let data = serde_json::json!({"format":"mp4", "durl":[{
            "url":"https://user@cdn.bilivideo.com/invalid",
            "backup_url":["https://cdn.bilivideo.cn/preview"]
        }]});
        assert_eq!(select_video(&data).unwrap().path(), "/preview");
        let split = serde_json::json!({"format":"mp4", "durl":[data["durl"][0].clone(), data["durl"][0].clone()]});
        assert_eq!(select_video(&split), Err(Error::NoVideo));
    }

    #[test]
    fn accepts_both_url_key_spellings_from_real_api() {
        // B 站新版 playurl 同时在同一个音轨对象里返回 baseUrl 与 base_url，
        // serde 不应因撞键报 duplicate field，且应取 snake_case 的值。
        let json = r#"{"code":0,"data":{"dash":{"audio":[
            {"bandwidth":65536,"baseUrl":"https://upos-sz-mirrorali.bilivideo.com/old.m4s",
             "base_url":"https://upos-sz-mirrorali.bilivideo.com/new.m4s"}
        ]}}}"#;
        let tracks = parse_audio(json).unwrap();
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].1.as_str(), "https://upos-sz-mirrorali.bilivideo.com/new.m4s");
    }

    #[test]
    fn accepts_camel_only_and_skips_empty_snake() {
        let camel_only = r#"{"code":0,"data":{"dash":{"audio":[
            {"bandwidth":1,"baseUrl":"https://cdn.bilivideo.cn/a.m4s"}
        ]}}}"#;
        assert_eq!(parse_audio(camel_only).unwrap().len(), 1);

        let empty_snake = r#"{"code":0,"data":{"dash":{"audio":[
            {"bandwidth":1,"baseUrl":"https://cdn.bilivideo.cn/a.m4s","base_url":""}
        ]}}}"#;
        // snake 为空时应回落到 camelCase
        assert_eq!(parse_audio(empty_snake).unwrap()[0].1.as_str(), "https://cdn.bilivideo.cn/a.m4s");
    }
}
