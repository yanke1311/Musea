//! 哔哩哔哩音源插件。包装现有的 bili / source / search / input 实现，不搬迁文件。
//!
//! B 站在新版里主要承担音乐现场、翻唱、多分 P 合集、音乐 UP 主、评论与字幕。
//! 资源身份为 `BV 号:CID`；历史收藏里未指定分 P 的记录保留为 `BV 号:0`，
//! 由本插件在首次播放时解析到第一 P。

use super::{Get, HttpMediaSource, MediaContext, MusicProvider, PlaybackSource, ProviderInfo, Resolved, ResourceKind, ResourceRef, SearchItem, SearchPage, SearchRequest, Capability};
use crate::error::Error;
use crate::session::{Track, TrackKey};
use crate::{input, search, source};

pub use source::{PartInfo, TrackMeta};

pub const ID: &str = super::ids::BILIBILI;
/// 媒体类型：B 站 DASH 音轨统一是 MP4 容器。
pub const CONTENT_TYPE: &str = "audio/mp4";

/// B 站接口 origin 与主站 Referer：Engine 的请求传输与各处网络访问共用同一份定义。
pub fn api_origin() -> &'static str { source::API }
pub fn referer() -> &'static str { source::REFERER }

/// 请求 B 站接口与 CDN 的 HTTP 客户端（不跟随跳转，读超时给足余量）。
pub fn make_client() -> Result<reqwest::Client, Error> { source::make_client() }

fn info() -> ProviderInfo {
    ProviderInfo {
        id: ID,
        name: "哔哩哔哩",
        description: "音乐现场、多分 P 合集、音乐 UP 主、字幕与评论",
        capabilities: &[
            Capability::Search, Capability::Playback, Capability::Lyrics, Capability::Recommendation,
            Capability::Comments, Capability::Video, Capability::Episodes, Capability::Account, Capability::LinkImport,
        ],
    }
}

pub struct BilibiliProvider {
    info: ProviderInfo,
}

/// 把 BVID 与 CID 组装成资源 ID。
pub fn episode_id(bvid: &str, cid: u64) -> String {
    format!("{bvid}:{cid}")
}

/// 解析 B 站资源 ID；不是本插件格式时返回 None。CID 为 0 表示历史上未指定分 P。
pub fn parse_episode_id(source_id: &str) -> Option<(&str, u64)> {
    let (bvid, cid) = source_id.split_once(':')?;
    if !input::is_bvid(bvid) { return None; }
    let cid = cid.parse().ok()?;
    Some((bvid, cid))
}

/// B 站专属的媒体请求上下文：CDN 要求携带主站 Referer。
pub fn media_context() -> MediaContext {
    MediaContext { referer: Some(source::REFERER.to_owned()), content_type: CONTENT_TYPE.to_owned() }
}

/// 从统一资源键取回 B 站视频信息；非 B 站资源返回 None。
pub fn episode(key: &TrackKey) -> Option<(String, u64)> {
    if key.provider != ID { return None; }
    parse_episode_id(&key.source_id).map(|(bvid, cid)| (bvid.to_owned(), cid))
}

impl Default for BilibiliProvider {
    fn default() -> Self { Self::new() }
}

impl BilibiliProvider {
    pub fn new() -> Self {
        Self { info: info() }
    }

    /// 解析选集时同时返回第一 P，不能把用户显式选择的第 N P 写入首 P 缓存。
    pub fn episodes(&self, get: &Get<'_>, input: &str) -> Result<(TrackMeta, Vec<PartInfo>), Error> {
        let parsed = input::parse_input(input)?;
        source::fetch_view(get, &parsed.bvid)
    }

    /// 把链接解析成可播放条目。显式 `?p=N` 只取该分 P；否则整部视频的每个分 P 各一条。
    pub fn link_tracks(&self, get: &Get<'_>, input: &str, all: bool) -> Result<(Vec<Track>, u64), Error> {
        let parsed = input::parse_input(input)?;
        let (meta, parts) = source::fetch_view(get, &parsed.bvid)?;
        let first = source::pick_part(&parts, 1)?.cid;
        let selected = if parsed.explicit_part || !all {
            std::slice::from_ref(source::pick_part(&parts, parsed.part)?)
        } else { parts.as_slice() };
        Ok((selected.iter().map(|p| track_from(&parsed.bvid, &meta, p, parts.len())).collect(), first))
    }
}

/// B 站视频条目的统一歌曲模型：标题为「视频标题 · 分 P 名」（单 P 时即视频标题），
/// UP 主作为来源创作者，多分 P 的视频标题放在 album 位。
pub fn track_from(bvid: &str, meta: &source::TrackMeta, part: &source::PartInfo, total: usize) -> Track {
    let multiple = total > 1;
    Track {
        key: TrackKey { provider: ID.to_owned(), source_id: episode_id(bvid, part.cid) },
        title: if multiple { format!("{} · {}", meta.title, part.name) } else { meta.title.clone() },
        artist: meta.artist.clone(),
        cover: meta.cover.clone(),
        album: multiple.then(|| meta.title.clone()),
        duration_ms: (part.duration_secs > 0).then(|| u64::from(part.duration_secs) * 1000),
    }
}

impl MusicProvider for BilibiliProvider {
    fn info(&self) -> &ProviderInfo { &self.info }

    fn parse_link(&self, input_text: &str) -> Result<ResourceRef, Error> {
        let parsed = input::parse_input(input_text)?;
        let id = if parsed.explicit_part { format!("{}?p={}", parsed.bvid, parsed.part) } else { parsed.bvid };
        Ok(ResourceRef { provider: ID.to_owned(), kind: ResourceKind::Video, id })
    }

    fn search(&self, request: &SearchRequest, get: &Get<'_>) -> Result<SearchPage, Error> {
        if request.page == 0 { return Err(Error::InvalidInput); }
        let page = request.page.to_string();
        let body = get(source::SEARCH_PATH, &[("search_type", "video"), ("keyword", request.keyword.as_str()), ("page", page.as_str())])?;
        let page = search::parse(&body, request.page)?;
        Ok(SearchPage {
            items: page.items.into_iter().map(|row| SearchItem {
                provider: ID.to_owned(),
                kind: ResourceKind::Video,
                id: row.bvid,
                title: row.title,
                subtitle: row.author,
                cover: row.cover,
                duration: row.duration,
                // 搜索结果是视频，可能含多个分 P；用户选集后才落成可播放条目。
                track: None,
            }).collect(),
            has_more: page.has_more,
        })
    }

    fn resolve(&self, track: &Track, _refresh: bool, get: &Get<'_>) -> Result<Resolved, Error> {
        let (bvid, cid) = parse_episode_id(&track.key.source_id).ok_or(Error::InvalidInput)?;
        // 历史收藏未指定分 P：先取第一 P，再把更精确的身份交还给 Engine 持久化。
        let (cid, refined) = if cid == 0 {
            let (_, parts) = source::fetch_view(get, bvid)?;
            let first = source::pick_part(&parts, 1)?;
            (first.cid, Some(TrackKey { provider: ID.to_owned(), source_id: episode_id(bvid, first.cid) }))
        } else {
            (cid, None)
        };
        let tracks = source::fetch_audio(get, bvid, cid)?;
        Ok(Resolved {
            refined,
            source: PlaybackSource::Http(HttpMediaSource { tracks, context: media_context() }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn episode_ids_round_trip_and_keep_legacy_zero() {
        assert_eq!(episode_id("BV1na4y1V7so", 36833199198), "BV1na4y1V7so:36833199198");
        assert_eq!(parse_episode_id("BV1na4y1V7so:0"), Some(("BV1na4y1V7so", 0)));
        assert_eq!(parse_episode_id("BV1na4y1V7so:-1"), None);
        assert_eq!(parse_episode_id("netease:123"), None);
        assert_eq!(parse_episode_id("BV1na4y1V7s"), None);
    }

    #[test]
    fn links_resolve_to_video_resources() {
        let provider = BilibiliProvider::new();
        let link = provider.parse_link("https://www.bilibili.com/video/BV1na4y1V7so/?p=2").unwrap();
        assert_eq!((link.kind, link.id.as_str()), (ResourceKind::Video, "BV1na4y1V7so?p=2"));
        assert_eq!(provider.parse_link("BV1na4y1V7so").unwrap().id, "BV1na4y1V7so");
        assert!(matches!(provider.parse_link("https://music.163.com/song?id=1"), Err(Error::InvalidInput)));
    }

    #[test]
    fn legacy_unresolved_favorite_is_refined_to_its_first_part() {
        const VIEW: &str = r#"{"code":0,"message":"0","data":{"title":"测试曲","pic":"https://i0.hdslb.com/c.jpg","owner":{"name":"UP"},"pages":[{"cid":111,"part":"P1","duration":274},{"cid":222,"part":"P2"}]}}"#;
        const PLAY: &str = r#"{"code":0,"message":"0","data":{"dash":{"audio":[{"bandwidth":65536,"baseUrl":"https://cdn.bilivideo.cn/a.m4s"}]}}}"#;
        let provider = BilibiliProvider::new();
        let requested = std::cell::RefCell::new(Vec::new());
        let get = |path: &str, params: &[(&str, &str)]| {
            let params: Vec<(String, String)> = params.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
            requested.borrow_mut().push((path.to_owned(), params));
            Ok(if path.ends_with("/view") { VIEW } else { PLAY }.to_owned())
        };
        let legacy = Track {
            key: TrackKey { provider: ID.into(), source_id: "BV1na4y1V7so:0".into() },
            title: "旧收藏".into(), artist: String::new(), cover: String::new(), album: None, duration_ms: None,
        };
        let resolved = provider.resolve(&legacy, false, &get).unwrap();
        assert_eq!(resolved.refined.map(|key| key.source_id).as_deref(), Some("BV1na4y1V7so:111"));
        assert!(requested.borrow()[1].1.contains(&("cid".to_owned(), "111".to_owned())));
        // 已指定分 P 的资源不再请求视频详情。
        requested.borrow_mut().clear();
        let exact = Track { key: TrackKey { provider: ID.into(), source_id: "BV1na4y1V7so:222".into() }, ..legacy };
        let resolved = provider.resolve(&exact, false, &get).unwrap();
        assert!(resolved.refined.is_none());
        assert_eq!(requested.borrow().len(), 1);
    }

    #[test]
    fn search_rows_are_videos_without_a_playable_key() {
        let provider = BilibiliProvider::new();
        let page = provider.search(
            &SearchRequest { keyword: "歌".into(), kinds: vec![], page: 1 },
            &|_, _| Ok(r#"{"code":0,"data":{"numPages":2,"result":[{"bvid":"BV1na4y1V7so","title":"<em class=\"keyword\">歌</em>","author":"UP","pic":"//i0.hdslb.com/a.jpg","duration":"162:2"}]}}"#.into()),
        ).unwrap();
        assert!(page.has_more);
        assert_eq!(page.items[0].id, "BV1na4y1V7so");
        assert_eq!((page.items[0].title.as_str(), page.items[0].subtitle.as_str()), ("歌", "UP"));
        assert!(page.items[0].track.is_none(), "视频搜索结果要等选集后才是可播放条目");
    }
}
