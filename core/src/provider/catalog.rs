//! 目录与扫码会话只归搜索 Worker 持有。凭证不进入 QML、SQLite、媒体代理或日志。
mod video;
mod rights;
pub(super) use rights::Rights;
use super::{AccountState, Capability, ProviderRegistry, ResourceKind, ids};
use crate::{credentials, error::Error, ffi};
use netease_qq_music_api::{
    MusicClient, MusicClientError,
    client::{LoginSession, LoginTokenRef},
    models::{LoginStatus, LoginToken, Platform, Song},
};
use reqwest::{
    Client,
    header::{COOKIE, HeaderValue, REFERER},
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock},
    time::{Duration, Instant},
};

static CLIENT: LazyLock<MusicClient> = LazyLock::new(|| {
    // HTTP 与 QQ 登录的 WebSocket 依赖启用了两套 rustls 后端。保留宿主已有配置，
    // 未指定时选用与 Musea 现有 HTTP 客户端一致的 ring。
    let _ = rustls::crypto::ring::default_provider().install_default();
    MusicClient::new()
});

fn platform(id: &str) -> Result<Platform, Error> {
    match id {
        ids::NETEASE => Ok(Platform::Netease),
        ids::QQMUSIC => Ok(Platform::Tencent),
        _ => Err(Error::InvalidInput),
    }
}

fn failure(error: MusicClientError) -> Error {
    // 上游错误可能包含完整 URL 和请求参数，禁止向界面或日志透传。
    match error {
        MusicClientError::TencentLoginFailed => Error::Unsupported(
            "QQ 音乐未确认本次登录，请刷新二维码，用 QQ 音乐 App 重新扫码".into(),
        ),
        MusicClientError::LoginBusiness(20279) => Error::Unsupported(
            "QQ 音乐登录设备可能已满。请在手机 QQ 音乐「设置 → 设备管理」检查后重试。".into(),
        ),
        MusicClientError::LoginBusiness(_) => Error::Unsupported(
            "平台拒绝了本次授权请求，请查看官方 App 的安全验证提示。".into(),
        ),
        MusicClientError::LoginField("NCM_SESSION") => Error::Unsupported(
            "网易云已确认授权，但没有返回有效登录凭证。请检查网易云音乐的设备验证提示。".into(),
        ),
        MusicClientError::LoginField("NCM_CSRF") => Error::Unsupported(
            "网易云未返回完整的校验信息，请重新扫码。".into(),
        ),
        MusicClientError::LoginField("NCM_QR") => Error::Unsupported(
            "网易云创建授权请求时没有返回有效的二维码标识。".into(),
        ),
        MusicClientError::LoginField(_) => Error::Unsupported(
            "QQ 音乐返回了不完整的授权响应，无法解析。".into(),
        ),
        MusicClientError::InvalidTencentLoginTokenField("musickey") => Error::Unsupported(
            "QQ 音乐未签发登录凭证。请在手机 QQ 音乐「设置 → 设备管理」检查设备数量，若已达上限，移除不用的设备后再扫码。".into(),
        ),
        MusicClientError::InvalidTencentLoginTokenField(_) => Error::Unsupported(
            "QQ 音乐未返回有效的账号标识。".into(),
        ),
        MusicClientError::NeteaseLoginTokenInvalid => Error::Unsupported(
            "网易云未返回完整的续期凭证，请重新授权。".into(),
        ),
        MusicClientError::TencentLoginCanceled => Error::Unsupported("已取消扫码".into()),
        MusicClientError::NeteaseUnexpectedLoginStatus(_) => {
            Error::Unsupported("网易云未确认登录，请在网易云音乐中检查授权状态。".into())
        }
        MusicClientError::TencentMqttLogin(reason) if reason.contains("timed out") => {
            Error::Network("QQ 音乐扫码通知通道连接超时".into())
        }
        MusicClientError::TencentMqttLogin(reason) if reason.contains("subscribe") => {
            Error::Network("QQ 音乐授权通知订阅失败".into())
        }
        MusicClientError::TencentMqttLogin(_) => {
            Error::Network("QQ 音乐扫码连接中断，请刷新二维码".into())
        }
        MusicClientError::NetworkError(err) if err.is_status() => {
            let code = err.status().map(|s|s.as_u16()).unwrap_or_default();
            let hint = match code {
                429 => "请求过于频繁，请稍后再试",
                401 | 403 => "平台拒绝访问，请检查账号状态",
                500..=599 => "平台服务暂不可用，请稍后再试",
                _ => "平台未接受本次请求，请稍后重试",
            };
            Error::Network(format!("[HTTP_{code}] {hint}"))
        }
        MusicClientError::NetworkError(err) if err.is_timeout() => {
            Error::Network("[TIMEOUT] 平台响应超时".into())
        }
        MusicClientError::NetworkError(err) if err.is_decode() => {
            Error::Unsupported("无法解析平台响应，请稍后重试".into())
        }
        MusicClientError::NetworkError(err) => {
            let fallback = if err.is_connect() {
                "[CONNECT] 无法连接平台"
            } else if err.is_body() {
                "[BODY] 接收响应正文时连接中断"
            } else if err.is_request() {
                "[REQUEST] 请求发送失败，未收到有效响应头"
            } else {
                "[TRANSPORT] 传输中断，未收到完整响应"
            };
            Error::Network(transport_reason(&err).unwrap_or(fallback).into())
        }
        MusicClientError::NeteaseLoginQrCode(_) => Error::Unsupported("网易云授权图片生成失败".into()),
        _ => Error::Network("平台未返回可用结果，请稍后重试".into()),
    }
}

// Never return the source message itself: it may contain authorization parameters.
fn transport_reason(error: &(dyn std::error::Error + 'static)) -> Option<&'static str> {
    use std::io::ErrorKind;
    let mut cause = Some(error);
    while let Some(e) = cause {
        if let Some(io) = e.downcast_ref::<std::io::Error>() {
            match io.kind() {
                ErrorKind::ConnectionReset => return Some("[RESET] 连接被重置"),
                ErrorKind::ConnectionAborted => return Some("[ABORTED] 连接被中止"),
                ErrorKind::BrokenPipe => return Some("[BROKEN_PIPE] 写入请求时连接已关闭"),
                ErrorKind::UnexpectedEof => return Some("[EOF] 响应尚未完成，连接已关闭"),
                ErrorKind::NetworkUnreachable | ErrorKind::HostUnreachable => return Some("[UNREACHABLE] 网络或目标主机不可达"),
                ErrorKind::ConnectionRefused => return Some("[REFUSED] 目标拒绝连接"),
                ErrorKind::TimedOut => return Some("[TIMEOUT] 底层连接超时"),
                _ => {}
            }
        }
        let reason = e.to_string().to_ascii_lowercase();
        if reason.contains("certificate") || reason.contains("tls handshake") {
            return Some("[TLS] 安全连接或证书验证失败，请检查设备时间和网络代理");
        }
        if reason.contains("dns") || reason.contains("lookup address") {
            return Some("[DNS] 无法解析平台域名，请检查网络和 DNS 设置");
        }
        if reason.contains("before message completed") || reason.contains("unexpected eof") {
            return Some("[EOF] 响应尚未完成，连接已关闭");
        }
        cause = e.source();
    }
    None
}

fn retry_poll(failures: &mut u8, reason: &str) -> Option<String> {
    let code = reason.strip_prefix('[')?.split_once(']')?.0;
    if *failures >= 3 || !matches!(code, "RESET" | "EOF" | "ABORTED" | "BROKEN_PIPE"
        | "UNREACHABLE" | "TIMEOUT" | "BODY" | "REQUEST" | "TRANSPORT" | "CONNECT" | "DNS"
        | "HTTP_502" | "HTTP_503" | "HTTP_504") {
        return None;
    }
    *failures += 1;
    Some("retry".into())
}

struct Attempt {
    id: String,
    number: u64,
    qr: LoginSession<'static>,
    start: Instant,
    confirmed: Option<LoginToken>,
    poll_failures: u8,
}

#[derive(Default)]
pub struct Catalog {
    profiles: HashMap<String, (String, String)>,
    attempt: Option<Attempt>,
}

impl Catalog {
    pub async fn begin(
        &mut self,
        id: &str,
        number: u64,
        registry: &ProviderRegistry,
    ) -> Result<String, Error> {
        let platform = platform(id)?;
        let plugin = registry.get(id)?;
        if !registry.is_enabled(id) {
            return Err(Error::ProviderDisabled(plugin.info().name.into()));
        }
        if registry.account(id) == AccountState::SignedIn {
            return Err(Error::Unsupported("请先退出当前平台账号".into()));
        }
        if let Some(previous) = self.attempt.take() {
            registry.set_account(&previous.id, AccountState::SignedOut);
        }
        let qr = CLIENT
            .login()
            .platform(platform)
            .session()
            .send()
            .await
            .map_err(failure)?;
        let image = qr.qr_code().to_owned();
        if !image.starts_with("data:image/png;base64,iVBOR") || image.len() > 512 * 1024 {
            return Err(Error::Unsupported("平台未返回有效二维码".into()));
        }
        self.attempt = Some(Attempt {
            id: id.into(),
            number,
            qr,
            start: Instant::now(),
            confirmed: None,
            poll_failures: 0,
        });
        registry.set_account(id, AccountState::SigningIn);
        Ok(image)
    }

    pub(crate) fn authorization_url(&self, number: u64) -> Option<String> {
        self.attempt.as_ref().filter(|a| a.number == number && a.confirmed.is_none())
            .and_then(|a| a.qr.authorization_url())
    }

    pub async fn poll(
        &mut self,
        number: u64,
        registry: &ProviderRegistry,
    ) -> Result<String, Error> {
        let Some(a) = self.attempt.as_mut().filter(|a| a.number == number) else {
            return Ok("expired".into());
        };
        if !registry.is_enabled(&a.id) || a.start.elapsed() >= Duration::from_secs(180) {
            self.cancel(number, registry);
            return Ok("expired".into());
        }
        let status = tokio::time::timeout(Duration::from_secs(18), a.qr.status()).await;
        if status.as_ref().is_ok_and(|s| s.is_ok()) {
            a.poll_failures = 0;
        }
        match status {
            Ok(Ok(LoginStatus::WaitingScan)) => Ok("waiting".into()),
            Ok(Ok(LoginStatus::WaitingConfirm)) => Ok("scanned".into()),
            Ok(Ok(LoginStatus::Success(token))) => {
                a.confirmed = Some(token);
                Ok("confirmed".into())
            }
            other => {
                let result = match other {
                    Ok(Err(e)) => Err(failure(e)),
                    Err(_) => Err(Error::Network("[TIMEOUT] 等待确认超时".into())),
                    _ => Ok("expired".into()),
                };
                // Only NetEase's status query can be repeated without consuming a ticket.
                if a.id == ids::NETEASE && let Err(Error::Network(reason)) = &result
                    && let Some(status) = retry_poll(&mut a.poll_failures, reason)
                {
                    return Ok(status);
                }
                self.cancel(number, registry);
                result
            }
        }
    }

    pub async fn commit(
        &mut self,
        number: u64,
        registry: &ProviderRegistry,
    ) -> Result<String, Error> {
        let pending = self
            .attempt
            .as_ref()
            .filter(|a| a.number == number && a.confirmed.is_some())
            .ok_or(Error::InvalidInput)?;
        if !registry.is_enabled(&pending.id) {
            self.cancel(number, registry);
            return Err(Error::InvalidInput);
        }
        let Some(Attempt {
            id,
            confirmed: Some(token),
            ..
        }) = self.attempt.take()
        else {
            return Err(Error::InvalidInput);
        };
        registry.set_account(&id, AccountState::SignedOut);
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        {
            let saved = serde_json::to_string(&token)
                .map_err(|_| Error::Storage("无法编码登录态".into()))?;
            credentials::save(&id, &saved)?;
        }
        self.profiles.remove(&id);
        if let Ok(profile) = profile(&token).await {
            self.profiles.insert(id.clone(), profile);
        }
        registry.install_session(&id, token).await;
        Ok(id)
    }

    pub async fn restore(&mut self, id: &str, registry: &ProviderRegistry) -> Result<bool, Error> {
        platform(id)?;
        if !registry.is_enabled(id) || registry.account(id) == AccountState::SignedIn {
            return Ok(false);
        }
        let Some(saved) = credentials::load(id)? else {
            return Ok(false);
        };
        self.restore_saved(id, saved.as_bytes(), registry).await
    }

    pub(crate) async fn restore_saved(
        &mut self,
        id: &str,
        saved: &[u8],
        registry: &ProviderRegistry,
    ) -> Result<bool, Error> {
        platform(id)?;
        if !registry.is_enabled(id) || registry.account(id) == AccountState::SignedIn {
            return Ok(false);
        }
        let token: LoginToken = serde_json::from_slice(saved)
            .map_err(|_| Error::Storage("登录态无效，请重新扫码".into()))?;
        let name = registry.get(id)?.info().name;
        if valid_login(id, &token).is_none() {
            registry.set_account(id, AccountState::Expired);
            return Err(Error::LoginExpired(name.into()));
        }
        // 仅在平台确认当前用户身份后展示来源。网络失败时保留原凭据。
        let user = profile(&token).await.map_err(|e| match e {
            Error::NoData => {
                registry.set_account(id, AccountState::Expired);
                Error::LoginExpired(name.into())
            }
            other => other,
        })?;
        if !registry.is_enabled(id) {
            return Ok(false);
        }
        self.profiles.insert(id.into(), user);
        registry.install_session(id, token).await;
        Ok(true)
    }

    pub fn cancel(&mut self, number: u64, registry: &ProviderRegistry) {
        if self.attempt.as_ref().is_some_and(|a| a.number == number)
            && let Some(a) = self.attempt.take()
        {
            registry.set_account(&a.id, AccountState::SignedOut);
        }
    }

    pub fn logout(&mut self, id: &str, registry: &ProviderRegistry) -> Result<(), Error> {
        platform(id)?;
        credentials::clear(id)?;
        self.profiles.remove(id);
        registry.set_account(id, AccountState::SignedOut);
        Ok(())
    }

    pub fn profile(&self, id: &str) -> Option<&(String, String)> {
        self.profiles.get(id)
    }

    pub async fn search(
        &self,
        id: &str,
        query: &str,
        page: u32,
        reg: &ProviderRegistry,
    ) -> Result<ffi::SearchPage, Error> {
        let token = reg.session(id, Capability::Search)?;
        let auth = reg.authorize(id, &token)?;
        let result = MusicClient::new()
            .search()
            .platform(platform(id)?)
            .login(auth)
            .keyword(query)
            .offset(u64::from(page - 1) * 20)
            .limit(20)
            .song()
            .send()
            .await
            .map_err(failure)?;
        let mut items = songs(id, result.songs);
        reg.filter_songs(id, &token, &mut items).await?;
        Ok(ffi::SearchPage {
            items,
            has_more: result.more,
        })
    }

    pub async fn browse(
        &self,
        id: &str,
        kind: &str,
        key: &str,
        reg: &ProviderRegistry,
    ) -> Result<Vec<ffi::SearchItem>, Error> {
        let p = platform(id)?;
        let cap = match kind {
            "recommend" | "daily" | "artists" | "live" => Capability::Recommendation,
            "charts" | "chart" => Capability::Ranking,
            "playlist" => Capability::Playlist,
            "videos" | "liveVideos" => Capability::Video,
            _ => return Err(Error::InvalidInput),
        };
        let session = reg.session(id, cap)?;
        let token = session.as_ref();
        let auth = reg.authorize(id, token)?;
        let mut rows = match kind {
            "videos" | "liveVideos" => {
                let rows = if kind == "videos" {
                    video::search(id, token, key).await?
                } else {
                    video::live(id, token, key).await?
                };
                reg.check_session(id, &session)?;
                Ok(rows)
            }
            "live" => live_tracks(id, session.clone(), key).await,
            "artists" => artist_cards(id, session.clone(), key).await,
            "daily" => daily(token).await,
            "recommend" if id == ids::QQMUSIC => qq_recommendations(token).await,
            "recommend" => {
                let result = MusicClient::new()
                    .discover()
                    .platform(p)
                    .login(auth)
                    .recommend_playlist()
                    .send()
                    .await
                    .map_err(failure)?;
                Ok(result
                    .playlists
                    .into_iter()
                    .map(|r| card(id, r.id, r.name, r.pic_url))
                    .collect())
            }
            "charts" => {
                let result = MusicClient::new()
                    .discover()
                    .platform(p)
                    .login(auth)
                    .toplist_list()
                    .send()
                    .await
                    .map_err(failure)?;
                Ok(result
                    .toplists
                    .into_iter()
                    .map(|r| card(id, r.id, r.name, r.pic_url.unwrap_or_default()))
                    .collect())
            }
            "chart" | "playlist" if valid_id(key) => {
                let client = MusicClient::new();
                let detail = client.detail().platform(p).login(auth);
                let result = if kind == "chart" {
                    detail.toplist().id(key).send().await
                } else {
                    detail.playlist().id(key).send().await
                };
                match result {
                    Ok(r) if !r.songs.is_empty() => Ok(songs(id, r.songs)),
                    _ if id == ids::NETEASE && key.parse::<u64>().is_ok() => {
                        let body = metadata(token, "https://music.163.com/api/v6/playlist/detail")?
                            .query(&[("id", key), ("n", "500")])
                            .send()
                            .await
                            .map_err(network)?
                            .json::<Value>()
                            .await
                            .map_err(network)?;
                        track_rows(id, &body["playlist"]["tracks"])
                    }
                    Err(err) => Err(failure(err)),
                    _ => Err(Error::NoData),
                }
            }
            _ => Err(Error::InvalidInput),
        }?;
        if kind == "chart" {
            for (index, row) in rows.iter_mut().enumerate() { row.rank = index as u32 + 1; }
        }
        if matches!(kind, "daily" | "live" | "chart" | "playlist") {
            reg.filter_songs(id, &session, &mut rows).await?;
        }
        Ok(rows)
    }
}

impl ProviderRegistry {
    pub(crate) fn export_session(&self, id: &str) -> Result<Vec<u8>, Error> {
        let token = self.session(id, Capability::Account)?;
        self.authorize(id, &token)?;
        serde_json::to_vec(token.as_ref()).map_err(|_| Error::Storage("无法编码登录态".into()))
    }

    async fn install_session(&self, id: &str, token: LoginToken) {
        let token=Arc::new(token);
        self.shared_mut(|s| {
            s.rights.remove(id);
            s.sessions.insert(id.into(), token.clone());
            s.accounts.insert(id.into(), AccountState::SignedIn);
        });
        self.refresh_membership(id, &token).await;
    }

    fn session(&self, id: &str, cap: Capability) -> Result<Arc<LoginToken>, Error> {
        self.require(id, cap)?;
        self.shared(|s| s.sessions.get(id).cloned())
            .ok_or_else(|| Error::LoginRequired(id.into()))
    }

    fn authorize<'a>(&self, id: &str, token: &'a LoginToken) -> Result<LoginTokenRef<'a>, Error> {
        valid_login(id, token).ok_or_else(|| {
            self.set_account(id, AccountState::Expired);
            Error::LoginExpired(id.into())
        })
    }

    pub(crate) async fn song_lyrics(
        &self,
        key: &crate::session::TrackKey,
    ) -> Result<ffi::Subtitles, Error> {
        if !song_key(key) || key.source_id.starts_with("mv:") {
            return Err(Error::InvalidInput);
        }
        let id = key.provider.as_str();
        let token = self.session(id, Capability::Lyrics)?;
        let client = MusicClient::new();
        let request = client
            .playback()
            .platform(platform(id)?)
            .login(self.authorize(id, &token)?)
            .lyric()
            .id(key.source_id.as_str());
        let result = tokio::time::timeout(Duration::from_secs(8), request.send())
            .await
            .map_err(|_| Error::Network("歌词请求超时".into()))?
            .map_err(|_| Error::Network("暂时无法读取歌词".into()))?;
        self.check_session(id, &token)?;
        if result.id != key.source_id {
            return Err(Error::Unsupported("歌词与当前歌曲不匹配".into()));
        }
        Ok(crate::lyrics::music_document(
            &result.lyric,
            result.trans_lyric.as_deref().unwrap_or(""),
        ))
    }

    fn check_session(&self, id: &str, token: &Arc<LoginToken>) -> Result<(), Error> {
        if self.shared(|s| {
            s.enabled.get(id).copied().unwrap_or(true)
                && s.sessions.get(id).is_some_and(|t| Arc::ptr_eq(t, token))
        }) {
            Ok(())
        } else {
            Err(Error::LoginRequired(id.into()))
        }
    }

    pub(crate) async fn resolve_song(
        &self,
        key: &crate::session::TrackKey,
    ) -> Result<super::Resolved, Error> {
        let id = key.provider.as_str();
        let token = self.session(id, Capability::Playback)?;
        if let Some(vid) = key.source_id.strip_prefix("mv:") {
            self.authorize(id, &token)?;
            let plan = video::resolve(id, &token, vid).await?;
            self.check_session(id, &token)?;
            return Ok(plan);
        }
        // 搜索线程的 current_thread runtime 空闲时不会驱动其连接池。
        // 播放请求只共享授权，不能复用搜索线程上建立的 HTTP 连接。
        let result = MusicClient::new()
            .playback()
            .platform(platform(id)?)
            .login(self.authorize(id, &token)?)
            .url()
            .id(key.source_id.as_str())
            .send()
            .await
            .map_err(failure)?;
        self.check_session(id, &token)?;
        if result.id != key.source_id || result.url.is_empty() {
            return Err(Error::Unsupported(
                "平台未向当前账号提供此歌曲的播放权限".into(),
            ));
        }
        media_plan(id, &result.url)
    }
}

pub(crate) fn song_key(key: &crate::session::TrackKey) -> bool {
    if let Some(vid) = key.source_id.strip_prefix("mv:") {
        return video::valid_video(&key.provider, vid);
    }
    match key.provider.as_str() {
        ids::NETEASE => key.source_id.parse::<u64>().is_ok_and(|n| n > 0),
        ids::QQMUSIC => valid_id(&key.source_id),
        _ => false,
    }
}

fn media_plan(id: &str, raw: &str) -> Result<super::Resolved, Error> {
    http_plan(id, raw, false)
}

fn http_plan(id: &str, raw: &str, video: bool) -> Result<super::Resolved, Error> {
    use super::{AudioTrack, HttpMediaSource, MediaContext, PlaybackSource, Resolved};
    let mut url = reqwest::Url::parse(raw).map_err(|_| Error::NoAudio)?;
    let host = url.host_str().ok_or(Error::NoAudio)?;
    let allowed = match id {
        ids::NETEASE if video => host.ends_with(".vod.126.net"),
        ids::QQMUSIC if video => {
            host.ends_with(".tencentmusic.com") || host.ends_with(".tc.qq.com")
        }
        ids::NETEASE => host.ends_with(".music.126.net") || host.ends_with(".music.163.com"),
        ids::QQMUSIC => host.ends_with(".qqmusic.qq.com") || host.ends_with(".tc.qq.com"),
        _ => false,
    };
    if !allowed
        || !matches!(url.scheme(), "https" | "http")
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(Error::NoAudio);
    }
    url.set_scheme("https").map_err(|_| Error::NoAudio)?;
    let content_type = if video {
        if url.path().ends_with(".m3u8") {
            return Err(Error::Unsupported("不支持此视频格式".into()));
        }
        "video/mp4"
    } else {
        match url
            .path()
            .rsplit('.')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str()
        {
            "mp3" => "audio/mpeg",
            "m4a" | "mp4" => "audio/mp4",
            "flac" => "audio/flac",
            "ogg" => "audio/ogg",
            _ => return Err(Error::Unsupported("当前音频格式需要在原平台播放".into())),
        }
    };
    Ok(Resolved {
        refined: None,
        source: PlaybackSource::Http(HttpMediaSource {
            tracks: vec![AudioTrack {
                id: None,
                bandwidth: 0,
                codecs: None,
                urls: vec![url],
            }],
            context: MediaContext {
                referer: None,
                content_type: content_type.into(),
            },
        }),
    })
}

pub(crate) fn usable_session(id: &str, saved: &str) -> bool {
    serde_json::from_str::<LoginToken>(saved).is_ok_and(|token| valid_login(id, &token).is_some())
}

fn valid_login<'a>(id: &str, token: &'a LoginToken) -> Option<LoginTokenRef<'a>> {
    match token {
        LoginToken::Netease(t) if id == ids::NETEASE && !t.is_expired() => Some(t.into()),
        LoginToken::Tencent(t)
            if id == ids::QQMUSIC && t.expires_at().is_none_or(|e| e > unix_seconds()) =>
        {
            Some(t.into())
        }
        _ => None,
    }
}

fn unix_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn valid_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 96
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

fn artwork(url: String) -> String {
    let Ok(mut parsed) = reqwest::Url::parse(&url) else {
        return String::new();
    };
    if !matches!(parsed.scheme(), "https" | "http")
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.port().is_some()
        || !parsed.host_str().is_some_and(|host| {
            [
                ".gtimg.cn",
                ".qlogo.cn",
                ".qpic.cn",
                ".music.126.net",
                ".music.163.com",
                ".qq.com",
            ]
            .iter()
            .any(|suffix| host.ends_with(suffix))
        })
    {
        return String::new();
    }
    let _ = parsed.set_scheme("https");
    parsed.into()
}

fn card(id: &str, key: String, title: String, cover: String) -> ffi::SearchItem {
    ffi::SearchItem {
        rank: 0,
        provider: id.to_owned(),
        kind: ResourceKind::Playlist.code(),
        id: key,
        key: String::new(),
        title,
        author: String::new(),
        cover: artwork(cover),
        duration: String::new(),
    }
}

fn live_label(text: &str) -> bool {
    let lower = text.to_lowercase();
    [
        "演唱会",
        "现场",
        "音乐节",
        "巡演",
        "不插电",
        "演唱會",
        "現場",
        "ライブ",
    ]
    .iter()
    .any(|mark| text.contains(mark))
        || lower
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|part| part == "live")
            && (lower.contains("(live")
                || lower.contains("（live")
                || lower.contains("[live")
                || lower.ends_with(" live")
                || lower.contains("live at ")
                || lower.contains("live in ")
                || lower.contains(" live tour")
                || lower.contains(" live版"))
}

// 音乐平台只接收本平台的推荐歌手。搜索命中并不代表现场，必须有歌曲或专辑版本标记。
async fn live_tracks(
    id: &str,
    session: Arc<LoginToken>,
    key: &str,
) -> Result<Vec<ffi::SearchItem>, Error> {
    let query = crate::discovery::LiveQuery::parse(key)?;
    let p = platform(id)?;
    let client = Arc::new(MusicClient::new());
    let mut terms: Vec<_> = query
        .songs
        .iter()
        .take(3)
        .map(|s| format!("{} Live", s.artist))
        .collect();
    let topics = [
        "演唱会 Live",
        "歌手 现场",
        "音乐节 Live",
        "不插电 Live",
        "粤语 演唱会",
        "演唱会现场",
        "华语 Live",
        "巡演 Live",
    ];
    while terms.len() < 4 {
        terms.push(topics[(query.round % topics.len() + terms.len()) % topics.len()].into());
    }
    let mut tasks = tokio::task::JoinSet::new();
    for (order, term) in terms.into_iter().enumerate() {
        let client = client.clone();
        let session = session.clone();
        let source = id.to_owned();
        tasks.spawn(async move {
            tokio::time::sleep(Duration::from_millis(order as u64 * 240)).await;
            let result = client
                .search()
                .platform(p)
                .login(valid_login(&source, &session)?)
                .keyword(&term)
                .limit(24)
                .song()
                .send()
                .await
                .ok()?;
            let mut tracks = Vec::new();
            for mut song in result.songs {
                if song.pic_url.is_empty() || song.name.contains("伴奏") || song.artists.is_empty()
                {
                    continue;
                }
                if !live_label(&song.name) {
                    if !live_label(&song.album.name) {
                        continue;
                    }
                    song.name.push_str(" (Live)");
                }
                tracks.push(song);
            }
            Some((order, tracks))
        });
    }
    let mut groups = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(7), async {
        while let Some(result) = tasks.join_next().await {
            if let Ok(Some(group)) = result {
                groups.push(group)
            }
        }
    })
    .await;
    if groups.is_empty() {
        return Err(Error::Network("现场版本暂时无法获取".into()));
    }
    groups.sort_by_key(|g| g.0);
    let mut seen = std::collections::HashSet::new();
    Ok(songs(
        id,
        groups
            .into_iter()
            .flat_map(|(_, tracks)| tracks)
            .filter(|song| seen.insert(song.id.clone()))
            .collect(),
    )
    .into_iter()
    .filter(|row| !row.cover.is_empty())
    .collect())
}

fn songs(id: &str, items: Vec<Song>) -> Vec<ffi::SearchItem> {
    items
        .into_iter()
        .filter(|song| valid_id(&song.id) && !song.name.is_empty())
        .map(|song| {
            let author = song
                .artists
                .into_iter()
                .map(|a| a.name)
                .collect::<Vec<_>>()
                .join(" / ");
            ffi::SearchItem {
                rank: 0,
                provider: id.into(),
                kind: ResourceKind::Track.code(),
                key: format!("{id}:{}", song.id),
                id: song.id,
                title: song.name,
                author,
                cover: artwork(song.pic_url),
                duration: String::new(),
            }
        })
        .collect()
}

fn network(err: reqwest::Error) -> Error {
    let reason = if let Some(status) = err.status() {
        format!("[HTTP_{}] 目录服务暂不可用，请稍后重试", status.as_u16())
    } else if err.is_timeout() {
        "[TIMEOUT] 请求超时".into()
    } else if err.is_decode() {
        "[DECODE] 无法解析平台返回的数据".into()
    } else if err.is_connect() {
        "[CONNECT] 无法连接目录服务".into()
    } else {
        "[TRANSPORT] 未收到完整的目录响应".into()
    };
    Error::Network(reason)
}

// 仅向当前平台的固定 HTTPS 目录接口发送该平台的登录态，禁止自动重定向。
fn metadata(token: &LoginToken, url: &'static str) -> Result<reqwest::RequestBuilder, Error> {
    let (value, referer) = match token {
        LoginToken::Netease(t) if url.starts_with("https://music.163.com/") => {
            (t.to_cookie(), "https://music.163.com/")
        }
        LoginToken::Tencent(t) if url.starts_with("https://u.y.qq.com/") => {
            (t.to_cookie(), "https://y.qq.com/")
        }
        _ => return Err(Error::InvalidInput),
    };
    let mut header = HeaderValue::from_str(&value).map_err(|_| Error::InvalidInput)?;
    header.set_sensitive(true);
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(network)?;
    let request = if url == "https://u.y.qq.com/cgi-bin/musicu.fcg"
        || url.ends_with("/v3/song/detail")
        || url.ends_with("/recommend/songs")
        || url.ends_with("/cloudsearch/pc")
        || url.ends_with("/play/mv/url")
    {
        client.post(url)
    } else {
        client.get(url)
    };
    Ok(request.header(COOKIE, header).header(REFERER, referer))
}

async fn qq_data(
    token: &LoginToken,
    module: &str,
    method: &str,
    param: Value,
) -> Result<Value, Error> {
    let mut reply = metadata(token, "https://u.y.qq.com/cgi-bin/musicu.fcg")?
        .json(
            &json!({"comm":{"ct":24,"cv":0},"req":{"module":module,"method":method,"param":param}}),
        )
        .send()
        .await
        .map_err(network)?
        .json::<Value>()
        .await
        .map_err(network)?;
    if reply["code"] != 0 || reply["req"]["code"] != 0 {
        return Err(Error::Unsupported("QQ 音乐未返回有效目录数据".into()));
    }
    Ok(reply["req"]["data"].take())
}

async fn profile(token: &LoginToken) -> Result<(String, String), Error> {
    let v = match token {
        LoginToken::Netease(_) => {
            let mut data = metadata(token, "https://music.163.com/api/nuser/account/get")?
                .send()
                .await
                .map_err(network)?
                .json::<Value>()
                .await
                .map_err(network)?;
            if data["code"].as_i64().is_some_and(|code| code != 200) {
                return Err(Error::Unsupported("网易云账号校验失败，请重新登录".into()));
            }
            data["profile"].take()
        }
        LoginToken::Tencent(t) => {
            let account = serde_json::to_value(t).map_err(|_| Error::InvalidInput)?["music_id"]
                .as_u64()
                .ok_or(Error::InvalidInput)?
                .to_string();
            let mut data = qq_data(
                token,
                "userInfo.BaseUserInfoServer",
                "get_user_baseinfo_v2",
                json!({"vec_uin":[account],"need_profile":1}),
            )
            .await?;
            data["map_userinfo"][&account].take()
        }
    };
    let nick = v["nickname"]
        .as_str()
        .or_else(|| v["nick"].as_str())
        .filter(|s| !s.is_empty())
        .ok_or(Error::NoData)?;
    let url = [
        "avatarUrl",
        "headurl",
        "headUrl",
        "avatar",
        "logo",
        "ifpicurl",
    ]
    .iter()
    .find_map(|field| v[*field].as_str().filter(|s| !s.is_empty()))
    .unwrap_or_default();
    Ok((nick.into(), artwork(url.into())))
}

async fn qq_recommendations(token: &LoginToken) -> Result<Vec<ffi::SearchItem>, Error> {
    // 推荐卡片在不同账号下的数量不同，不能假定每个分组正好只有一项。
    let data = qq_data(
        token,
        "music.recommend.RecommendFeed",
        "get_recommend_feed",
        json!({"direction":0,"page":1,"v_cache":[],"v_uniq":[],"s_num":0}),
    )
    .await?;
    let mut rows = Vec::new();
    for shelf in array(&data["v_shelf"]) {
        for niche in array(&shelf["v_niche"]) {
            for row in array(&niche["v_card"]) {
                let Some(id) = identifier(&row["id"]) else {
                    continue;
                };
                let Some(title) = row["title"].as_str().filter(|s| !s.is_empty()) else {
                    continue;
                };
                if row["type"] != 900
                    && id.parse::<u64>().is_ok_and(|n| n > 0)
                    && !rows.iter().any(|r: &ffi::SearchItem| r.id == id)
                {
                    rows.push(card(
                        ids::QQMUSIC,
                        id,
                        title.into(),
                        row["cover"].as_str().unwrap_or_default().into(),
                    ));
                }
            }
        }
    }
    if rows.is_empty() {
        return Err(Error::Unsupported("QQ 音乐暂无可用推荐歌单".into()));
    }
    Ok(rows)
}

fn array(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn identifier(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|s| valid_id(s))
        .map(str::to_owned)
        .or_else(|| value.as_u64().map(|n| n.to_string()))
}

fn track_rows(id: &str, rows: &Value) -> Result<Vec<ffi::SearchItem>, Error> {
    let items: Vec<_> = array(rows)
        .iter()
        .filter_map(|row| {
            let key = identifier(&row["id"])?;
            let author = array(if row["ar"].is_array() {
                &row["ar"]
            } else {
                &row["artists"]
            })
            .iter()
            .filter_map(|a| a["name"].as_str())
            .collect::<Vec<_>>()
            .join(" / ");
            let cover = row["al"]["picUrl"]
                .as_str()
                .or_else(|| row["album"]["picUrl"].as_str())
                .unwrap_or_default();
            Some(ffi::SearchItem {
                rank: 0,
                provider: id.into(),
                kind: ResourceKind::Track.code(),
                key: format!("{id}:{key}"),
                id: key,
                title: row["name"].as_str()?.to_owned(),
                author,
                cover: artwork(cover.into()),
                duration: String::new(),
            })
        })
        .collect();
    if items.is_empty() {
        Err(Error::Unsupported("当前歌单未返回可用歌曲".into()))
    } else {
        Ok(items)
    }
}

fn is_daily(title: &str) -> bool {
    matches!(
        title.split_whitespace().collect::<String>().as_str(),
        "每日30首" | "今日私享" | "每日推荐"
    )
}

// 日推里的歌手优先，热歌榜补足。只使用精确匹配的艺人头像，避免把同名搜索结果当成歌手。
async fn artist_cards(
    id: &str,
    token: Arc<LoginToken>,
    key: &str,
) -> Result<Vec<ffi::SearchItem>, Error> {
    let mut names: Vec<String> = serde_json::from_str(key).map_err(|_| Error::InvalidInput)?;
    names.retain(|name| !name.trim().is_empty() && name.chars().count() <= 80);
    names.truncate(9);
    let personal = names.len();
    let p = platform(id)?;
    let auth = valid_login(id, &token).ok_or(Error::InvalidInput)?;
    let client = Arc::new(MusicClient::new());
    let hot = async {
        let lists = client
            .discover()
            .platform(p)
            .login(auth)
            .toplist_list()
            .send()
            .await
            .ok()?;
        let chart = lists.toplists.iter().find(|r| r.name.contains("热歌"))?;
        let detail = client
            .detail()
            .platform(p)
            .login(auth)
            .toplist()
            .id(&chart.id)
            .send()
            .await
            .ok()?;
        Some(detail.songs)
    };
    if let Ok(Some(chart)) = tokio::time::timeout(Duration::from_secs(4), hot).await {
        for song in chart {
            if names.len() >= 12 {
                break;
            }
            if let Some(a) = song.artists.first()
                && !a.name.is_empty()
                && !names.contains(&a.name)
            {
                names.push(a.name.clone());
            }
        }
    }
    let mut rows: Vec<_> = names
        .into_iter()
        .enumerate()
        .map(|(i, name)| ffi::SearchItem {
            rank: 0,
            provider: id.into(),
            kind: ResourceKind::Artist.code(),
            title: name,
            id: String::new(),
            key: String::new(),
            author: if i < personal {
                "推荐艺人"
            } else {
                "热门艺人"
            }
            .into(),
            cover: String::new(),
            duration: String::new(),
        })
        .collect();
    let mut tasks = tokio::task::JoinSet::new();
    for (i, row) in rows.iter().enumerate() {
        let name = row.title.clone();
        let token = token.clone();
        let client = client.clone();
        let source = id.to_owned();
        tasks.spawn(async move {
            tokio::time::sleep(Duration::from_millis(140 * i as u64)).await;
            let result = client
                .search()
                .platform(p)
                .login(valid_login(&source, &token)?)
                .keyword(&name)
                .limit(4)
                .artist()
                .send()
                .await
                .ok()?;
            let artist = result
                .artists
                .into_iter()
                .find(|a| a.name.trim().eq_ignore_ascii_case(name.trim()))?;
            Some((i, artist.id, artwork(artist.pic_url)))
        });
    }
    let _ = tokio::time::timeout(Duration::from_secs(5), async {
        while let Some(result) = tasks.join_next().await {
            if let Ok(Some((i, key, url))) = result {
                rows[i].id = key;
                rows[i].cover = url;
            }
        }
    })
    .await;
    Ok(rows)
}

async fn daily(token: &LoginToken) -> Result<Vec<ffi::SearchItem>, Error> {
    match token {
        LoginToken::Netease(_) => {
            let data = metadata(
                token,
                "https://music.163.com/api/v3/discovery/recommend/songs",
            )?
            .send()
            .await
            .map_err(network)?
            .json::<Value>()
            .await
            .map_err(network)?;
            if data["code"] != 200 {
                return Err(Error::Unsupported(format!(
                    "网易云每日推荐暂不可用（{}）",
                    data["code"].as_i64().unwrap_or_default()
                )));
            }
            track_rows(ids::NETEASE, &data["data"]["dailySongs"])
        }
        LoginToken::Tencent(t) => {
            // 按登录用户的推荐卡片定位，不能假定首项就是每日歌单。
            let id = qq_recommendations(token)
                .await?
                .into_iter()
                .find(|row| is_daily(&row.title))
                .map(|row| row.id)
                .ok_or_else(|| Error::Unsupported("QQ 音乐未提供每日推荐入口".into()))?;
            let list = MusicClient::new()
                .detail()
                .platform(Platform::Tencent)
                .login(t)
                .playlist()
                .id(id)
                .send()
                .await
                .map_err(failure)?;
            if list.songs.is_empty() {
                return Err(Error::NoData);
            }
            Ok(songs(ids::QQMUSIC, list.songs))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires both public login services; does not log in or persist credentials"]
    fn authorization_links_are_scoped_to_the_current_attempt() {
        let mut client = crate::new_video_search().unwrap();
        for (id, host, path, parameter) in [
            ("netease","","",""),
            ("qqmusic","y.qq.com","/m/client/qr_code_login/authorize.html","qrcode_id"),
        ] {
            let attempt = 123;
            let image = client.music_login(id, attempt).unwrap();
            assert!(image.starts_with("data:image/png;base64,"));
            assert!(client.authorization_url(attempt + 1).is_none());
            if id == "netease" {
                assert!(client.authorization_url(attempt).is_none(), "扫码页不能当作手机授权入口");
            } else {
                let raw = client.authorization_url(attempt).unwrap();
                let url = reqwest::Url::parse(&raw).unwrap();
                assert!(url.scheme() == "https" && url.host_str() == Some(host) && url.path() == path);
                assert!(url.query_pairs().any(|(k,v)| k == parameter && !v.is_empty()));
            }
            assert!(client.music_poll(attempt).unwrap() == "waiting");
            client.cancel_login(attempt);
            assert!(client.authorization_url(attempt).is_none());
        }
    }

    #[test]
    fn only_transient_poll_errors_get_three_retries() {
        let reset = std::io::Error::new(std::io::ErrorKind::ConnectionReset, "private");
        let reason = transport_reason(&reset).unwrap();
        let mut count = 0;
        for fatal in ["[HTTP_403] denied", "[TLS] certificate", "[HTTP_429] limited"] {
            assert!(retry_poll(&mut count, fatal).is_none());
        }
        for _ in 0..3 {
            assert_eq!(retry_poll(&mut count, reason).as_deref(), Some("retry"));
        }
        assert!(retry_poll(&mut count, reason).is_none());
    }

    #[test]
    fn login_messages_explain_failures_without_internal_details() {
        for (error, expected) in [
            (MusicClientError::LoginBusiness(20279), "设备管理"),
            (MusicClientError::NeteaseUnexpectedLoginStatus(-462), "未确认登录"),
            (MusicClientError::LoginField("NCM_SESSION"), "登录凭证"),
            (MusicClientError::LoginField("NCM_CSRF"), "校验信息"),
            (MusicClientError::TencentMqttLogin("private-content".into()), "连接中断"),
        ] {
            let msg = failure(error).user_message();
            assert!(msg.contains(expected));
            assert!(!msg.contains("private-content") && !msg.contains('['));
        }
    }

    #[test]
    fn qq_missing_session_suggests_device_check_only_for_missing_key() {
        let missing = |field| failure(MusicClientError::InvalidTencentLoginTokenField(field));
        let Error::Unsupported(hint) = missing("musickey") else {
            panic!("missing session is not a transport error");
        };
        assert!(hint.contains("设备管理"));
        assert!(!hint.contains("20279"));
        assert!(!missing("musicid").to_string().contains("设备管理"));
    }

    #[test]
    fn restored_credentials_are_scoped_and_expire() {
        use netease_qq_music_api::models::TencentLoginToken;
        for expiry in [Some(1), None] {
            let token =
                LoginToken::Tencent(TencentLoginToken::new(1, "fixture", "", "", expiry, 1));
            let saved = serde_json::to_string(&token).unwrap();
            let restored = serde_json::from_str(&saved).unwrap();
            assert!(valid_login(ids::NETEASE, &restored).is_none());
            assert_eq!(
                valid_login(ids::QQMUSIC, &restored).is_some(),
                expiry.is_none()
            );
        }
    }

    #[test]
    fn playback_requires_the_expected_cdn_and_an_audio_format() {
        let qq = "https://isure.stream.qqmusic.qq.com/test.mp3";
        assert!(media_plan(ids::QQMUSIC, qq).is_ok());
        assert!(media_plan(ids::NETEASE, qq).is_err());
        assert!(media_plan(ids::NETEASE, "http://m7.music.126.net/test.mp3").is_ok());
        for url in [
            "https://m7.music.126.net.example.org/test.mp3",
            "https://m7.music.126.net/test.bin",
            "file:///tmp/test.mp3",
        ] {
            assert!(media_plan(ids::NETEASE, url).is_err());
        }
    }

    #[test]
    fn live_versions_require_explicit_labels() {
        for title in [
            "晴天 (Live)",
            "巡回演唱会",
            "海阔天空（LIVE版）",
            "Live at Wembley",
        ] {
            assert!(live_label(title));
        }
        for title in ["Live Forever", "Alive", "I Live Here", "录音室版"] {
            assert!(!live_label(title));
        }
    }

    #[test]
    fn daily_uses_only_the_personal_card() {
        assert!(is_daily("每日 30 首"));
        assert!(is_daily("今日私享"));
        assert!(!is_daily("每日推荐收藏"));
        assert!(!is_daily("热歌榜"));
    }
    #[test]
    fn artwork_requires_a_platform_host() {
        assert_eq!(
            artwork("http://thirdqq.qlogo.cn/avatar".into()),
            "https://thirdqq.qlogo.cn/avatar"
        );
        assert!(artwork("https://q.qlogo.cn.example.org/img".into()).is_empty());
    }
}
