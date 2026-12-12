//! 媒体转发：仅监听 loopback 的动态端口，不透明令牌指向已校验的 HTTPS 音源。
//! 令牌按播放会话登记与撤销；旧会话令牌撤销后自然失效。

use axum::{
    Router,
    body::Body,
    extract::{Path, State},
    http::{self, HeaderMap, StatusCode},
    response::Response,
    routing::get,
};
use reqwest::{Client, Url};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use uuid::Uuid;

#[derive(Clone)]
pub struct MediaRouter {
    client: Client,
    referer: String,
    sources: Arc<RwLock<HashMap<Uuid, (Url, bool)>>>,
}

impl MediaRouter {
    pub fn new(client: Client, referer: impl Into<String>) -> Self {
        Self { client, referer: referer.into(), sources: Arc::new(RwLock::new(HashMap::new())) }
    }

    /// 登记一个音源，返回不透明的本地播放地址。
    pub fn register(&self, upstream: Url) -> Result<Uuid, String> {
        self.register_source(upstream, false)
    }

    pub fn register_video(&self, upstream: Url) -> Result<Uuid, String> {
        self.register_source(upstream, true)
    }

    fn register_source(&self, upstream: Url, video: bool) -> Result<Uuid, String> {
        let token = Uuid::new_v4();
        self.sources
            .write()
            .map_err(|_| "媒体路由状态异常".to_owned())?
            .insert(token, (upstream, video));
        Ok(token)
    }

    /// 撤销指定令牌；用于切歌时让旧会话地址立即失效。
    pub fn revoke(&self, token: Option<Uuid>) {
        if let Some(token) = token {
            if let Ok(mut map) = self.sources.write() {
                map.remove(&token);
            }
        }
    }

    pub fn url(&self, port: u16, token: Uuid) -> String {
        format!("http://127.0.0.1:{port}/audio/{token}")
    }

    pub fn video_url(&self, port: u16, token: Uuid) -> String {
        format!("http://127.0.0.1:{port}/video/{token}.mp4")
    }

    fn lookup(&self, token: &Uuid) -> Option<(Url, bool)> {
        self.sources.read().ok()?.get(token).cloned()
    }

    pub fn into_router(self) -> Router {
        Router::new()
            .route("/{kind}/{token}", get(proxy_media))
            .with_state(self)
    }
}

/// 只转发这些响应头；其余（尤其上游 Set-Cookie）一律丢弃。
pub const FORWARDED_HEADERS: [http::HeaderName; 3] = [
    http::header::CONTENT_LENGTH,
    http::header::CONTENT_RANGE,
    http::header::ACCEPT_RANGES,
];

/// 仅接受上游成功或 416；其余映射为网关错误。纯函数便于测试范围语义。
pub fn is_acceptable_upstream(status: StatusCode) -> bool {
    status.is_success() || status == StatusCode::RANGE_NOT_SATISFIABLE
}

async fn proxy_media(
    State(router): State<MediaRouter>,
    Path((kind, token)): Path<(String, String)>,
    method: http::Method,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    let (token, video) = match kind.as_str() {
        "audio" => (token.as_str(), false),
        "video" => (token.strip_suffix(".mp4").ok_or(StatusCode::NOT_FOUND)?, true),
        _ => return Err(StatusCode::NOT_FOUND),
    };
    let token = Uuid::parse_str(token).map_err(|_| StatusCode::NOT_FOUND)?;
    let (url, registered_as_video) = router.lookup(&token).ok_or(StatusCode::NOT_FOUND)?;
    if registered_as_video != video { return Err(StatusCode::NOT_FOUND); }
    let mut request = router.client.request(method, url).header(http::header::REFERER, router.referer.clone());
    if let Some(range) = headers.get(http::header::RANGE) {
        request = request.header(http::header::RANGE, range);
    } else if video {
        // Media3 omits Range for the initial read. Request a seekable response from the video CDN.
        request = request.header(http::header::RANGE, "bytes=0-");
    }
    let upstream = request.send().await.map_err(|_| StatusCode::BAD_GATEWAY)?;
    if !is_acceptable_upstream(upstream.status()) {
        return Err(StatusCode::BAD_GATEWAY);
    }
    let mut response = Response::builder().status(upstream.status());
    if upstream.status().is_success() {
        response = response.header(http::header::CONTENT_TYPE, if video { "video/mp4" } else { "audio/mp4" });
        if upstream.status() == StatusCode::PARTIAL_CONTENT
            && !upstream.headers().contains_key(http::header::ACCEPT_RANGES)
        {
            response = response.header(http::header::ACCEPT_RANGES, "bytes");
        }
    }
    for name in FORWARDED_HEADERS {
        if let Some(value) = upstream.headers().get(&name) {
            response = response.header(name, value);
        }
    }
    response
        .body(Body::from_stream(upstream.bytes_stream()))
        .map_err(|_| StatusCode::BAD_GATEWAY)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn router() -> MediaRouter {
        MediaRouter::new(reqwest::Client::new(), "https://www.bilibili.com/")
    }

    #[test]
    fn token_register_lookup_revoke() {
        let r = router();
        let url = Url::parse("https://cdn.bilivideo.com/a.m4s").unwrap();
        let token = r.register(url.clone()).unwrap();
        assert_eq!(r.lookup(&token), Some((url.clone(), false)));
        assert!(r.url(12345, token).contains(&token.to_string()));
        r.revoke(Some(token));
        assert_eq!(r.lookup(&token), None);
        r.revoke(None); // 无令牌撤销不 panic
        let video = r.register_video(url.clone()).unwrap();
        assert_eq!(r.lookup(&video), Some((url, true)));
        assert_eq!(r.video_url(12345, video), format!("http://127.0.0.1:12345/video/{video}.mp4"));
    }

    #[test]
    fn accepts_200_206_416_only() {
        assert!(is_acceptable_upstream(StatusCode::OK));
        assert!(is_acceptable_upstream(StatusCode::PARTIAL_CONTENT));
        assert!(is_acceptable_upstream(StatusCode::RANGE_NOT_SATISFIABLE));
        assert!(!is_acceptable_upstream(StatusCode::FORBIDDEN));
        assert!(!is_acceptable_upstream(StatusCode::INTERNAL_SERVER_ERROR));
    }
}
