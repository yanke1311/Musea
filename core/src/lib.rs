//! 幕声 Musea 的 Rust 业务核心。
//! 模块职责：provider（音源插件）/ input（输入解析）/ source（B 站来源解析）/ media（媒体转发）/
//! session（队列与会话状态机）/ store（本地存储）/ engine（编排）。
//! cxx 桥只做类型转换，不放业务规则。
//! discovery/engine/error/search/session/provider 对外公开，供 bindings/android 的 UniFFI 层复用；
//! 其余模块仍只在 crate 内可见。

mod bili;
mod credentials;
pub mod discovery;
pub mod home;
pub mod update;
pub mod engine;
pub mod error;
mod input;
pub mod lyrics;
pub mod media;
pub mod provider;
mod source;
pub mod search;
pub mod session;
pub mod store;

use engine::{Engine, FailureKind, PlaybackView};
use error::Error;
use provider::{AccountState, ResourceKind};
use provider::bilibili;
use session::{PlayOrder, PlayState, Track, TrackKey};

#[cxx::bridge(namespace = "musea")]
mod ffi {
    #[derive(Clone, Debug, Default)]
    struct UpdateInfo {
        version: String,
        notes: String,
        name: String,
        size: u64,
        digest: String,
    }

    /// 统一歌曲模型，来源 ID 仅在对应平台内有意义。
    struct Track {
        provider: String,
        source_id: String,
        title: String,
        artist: String,
        cover: String,
        album: String,
        duration_ms: u64,
    }

    struct QueueItem {
        entry_id: u64,
        track: Track,
    }

    struct Playback {
        state: String,
        session: u64,
        entry_id: u64,
        provider: String,
        source_id: String,
        title: String,
        artist: String,
        cover: String,
        album: String,
        duration_ms: u64,
        /// B 站专属便捷字段：当前曲目是 B 站视频时为 BV 号与 CID，其余来源为空/0。
        /// 选集、字幕、评论、视频预览仍是 B 站专属功能，桌面端按这两个字段驱动。
        cid: u64,
        bvid: String,
        source: String,
        message: String,
        resume_ms: u64,
        first_cid: u64,
        queue_changed: bool,
        has_next: bool,
        has_previous: bool,
        recovering: bool,
        recovery_remaining_ms: u64,
    }

    struct QueueSnapshot {
        queue: Vec<QueueItem>,
        duplicate_count: u64,
        stop: bool,
        clear_current: bool,
        has_next: bool,
        has_previous: bool,
    }

    struct VideoQueue {
        snapshot: QueueSnapshot,
        first_entry_id: u64,
    }

    struct FavoritePlayback {
        snapshot: QueueSnapshot,
        playback: Playback,
    }

    struct VideoParts {
        title: String,
        artist: String,
        cover: String,
        parts: Vec<VideoPart>,
    }

    struct VideoPart {
        cid: u64,
        name: String,
        duration_secs: u32,
    }

    struct Subtitles {
        status: String,
        language: String,
        needs_login: bool,
        lines: Vec<LyricLine>,
    }

    struct LyricLine {
        ms: u64,
        end_ms: u64,
        text: String,
        translation: String,
    }

    struct LoginQr {
        size: u32,
        cells: Vec<u8>,
    }

    struct LoginAccount {
        name: String,
        face: String,
        notice: String,
    }

    struct Comment {
        id: String,
        author: String,
        avatar: String,
        created_at: u64,
        by_uploader: bool,
        text: String,
        body_markup: String,
        replies: u64,
        likes: u64,
    }

    struct CommentPage {
        items: Vec<Comment>,
        total: u64,
        next: u32,
    }

    /// 搜索/推荐里的一条资源。`id` 是平台内资源 ID（B 站视频为 BV 号）；
    /// `key` 是可收藏的资源键（`provider:source_id`），不可收藏时为空。
    struct SearchItem {
        rank: u32,
        provider: String,
        kind: u8,
        id: String,
        key: String,
        title: String,
        author: String,
        cover: String,
        duration: String,
    }

    struct SearchPage {
        items: Vec<SearchItem>,
        has_more: bool,
    }

    struct Playlist {
        id: i64,
        name: String,
        count: u64,
    }

    struct Artist {
        name: String,
        tag: String,
    }

    /// 音源插件状态：启用、登录与可用能力相互独立。
    struct ProviderStatus {
        id: String,
        name: String,
        description: String,
        enabled: bool,
        /// AccountState 编码：0 未登录 / 1 登录中 / 2 已登录 / 3 已过期。
        account: u8,
        signed_in: bool,
        active: bool,
        notice: String,
        capabilities: Vec<u8>,
    }

    /// 设置页「账号」分类的一行。凭证永不出现在这里。
    struct AccountRow {
        provider: String,
        name: String,
        avatar: String,
        membership: String,
        /// 用户可见的状态文案（未登录 / 登录中 / 已过期）；已登录为空。
        state: String,
        preferred: bool,
    }

    extern "Rust" {
        type Library;
        fn new_library(data_dir: &str) -> Result<Box<Library>>;
        /// 用户主动切歌、移除当前曲目时调用：让进行中的自动恢复立即放弃取源。
        fn cancel_pending_recovery();
        /// 当前取消代次。界面报告播放器失败或播完时带上它，Engine 据此识别「出错之后用户已经操作过」。
        fn recovery_generation() -> u64;

        // 阶段 1：链接到播放
        type VideoSearch;
        type DiscoverySession;
        fn new_discovery_session() -> Box<DiscoverySession>;
        fn share_discovery_session(self: &mut VideoSearch, session: &DiscoverySession);
        fn new_video_search() -> Result<Box<VideoSearch>>;
        fn music_login(self: &mut VideoSearch, id: &str, attempt: u64) -> Result<String>;
        fn music_poll(self: &mut VideoSearch, attempt: u64) -> Result<String>;
        fn music_commit(self: &mut VideoSearch, attempt: u64) -> Result<String>;
        fn cache_tag(self: &VideoSearch, id: &str) -> String;
        fn music_restore(self: &mut VideoSearch, id: &str) -> Result<bool>;
        fn music_logout(self: &mut VideoSearch, id: &str) -> Result<()>;
        fn music_browse(self: &VideoSearch, id: &str, kind: &str, key: &str) -> Result<Vec<SearchItem>>;
        fn search_provider(self: &mut VideoSearch, keyword: &str, page: u32, scope: &str) -> Result<SearchPage>;
        fn check_update(current: &str, platform: &str, endpoint: &str) -> Result<UpdateInfo>;
        fn download_update(info: &UpdateInfo, path: &str, endpoint: &str) -> Result<()>;
        fn select_feed(request: &str) -> String;
        fn starter_picks() -> Vec<SearchItem>;
        fn music_lyrics(self: &VideoSearch, key: &str) -> Result<Subtitles>;
        fn subtitles(self: &VideoSearch, bvid: &str, cid: u64) -> Result<Subtitles>;
        fn generate_login(self: &mut VideoSearch, attempt: u64) -> Result<LoginQr>;
        fn poll_login(self: &mut VideoSearch, attempt: u64) -> Result<String>;
        fn commit_login(self: &mut VideoSearch, attempt: u64) -> Result<LoginAccount>;
        fn restore_login(self: &mut VideoSearch) -> Result<String>;
        fn account_face(self: &VideoSearch) -> String;
        fn cancel_login(self: &mut VideoSearch, attempt: u64);
        fn sign_out(self: &mut VideoSearch) -> Result<()>;
        fn accounts(self: &VideoSearch, preferred: &str) -> Result<Vec<AccountRow>>;
        fn comments(self: &mut VideoSearch, bvid: &str, page: u32, root: u64) -> Result<CommentPage>;
        fn discover(self: &VideoSearch, seed: &str) -> Result<Vec<SearchItem>>;
        fn starter_artists() -> Vec<Artist>;
        fn discover_artists(self: &VideoSearch, seed: &str) -> Result<Vec<Artist>>;
        fn preview_source(self: &VideoSearch, bvid: &str, cid: u64) -> Result<String>;
        fn publish_preview(self: &mut Library, bvid: &str, cid: u64, source: &str) -> Result<String>;
        fn clear_preview(self: &mut Library);
        fn open(self: &mut Library, input: &str) -> Result<QueueSnapshot>;
        fn video_parts(self: &Library, input: &str) -> Result<VideoParts>;
        fn enqueue_video(self: &mut Library, input: &str) -> Result<VideoQueue>;
        fn play(self: &mut Library, entry_id: u64) -> Result<Playback>;
        fn retry(self: &mut Library) -> Result<Playback>;
        fn report_ready(self: &mut Library, session: u64) -> Result<Playback>;
        /// 播放器出错。`kind` 对应 QMediaPlayer::Error，`position_ms` 为界面内存中最后有效的播放位置
        /// （没有采样时是本次要恢复到的断点），`generation` 是发出这份报告时的取消代次。
        fn report_failure(self: &mut Library, session: u64, kind: u8, reason: &str, position_ms: u64, generation: u64) -> Result<Playback>;
        fn report_pause(self: &mut Library, session: u64, paused: bool) -> Result<Playback>;
        /// 播放器报告播完。带上播放位置与时长，用于区分自然结束与提前断流。
        fn report_ended(self: &mut Library, session: u64, position_ms: u64, duration_ms: u64, generation: u64) -> Result<Playback>;

        // 阶段 2：队列
        fn queue(self: &Library) -> Result<Vec<QueueItem>>;
        fn queue_snapshot(self: &Library) -> Result<QueueSnapshot>;
        fn next(self: &mut Library) -> Result<Playback>;
        fn previous(self: &mut Library) -> Result<Playback>;
        fn remove(self: &mut Library, entry_id: u64) -> Result<QueueSnapshot>;
        fn remove_duplicates(self: &mut Library) -> Result<QueueSnapshot>;
        fn playback(self: &Library) -> Result<Playback>;
        fn has_next(self: &Library) -> Result<bool>;
        fn has_previous(self: &Library) -> Result<bool>;

        // 阶段 3：歌单与恢复
        fn save_playlist(self: &Library, name: &str) -> Result<i64>;
        fn playlists(self: &Library) -> Result<Vec<Playlist>>;
        fn load_playlist(self: &mut Library, id: i64) -> Result<QueueSnapshot>;
        fn delete_playlist(self: &Library, id: i64) -> Result<()>;
        fn add_favorite(self: &Library, track: &Track) -> Result<()>;
        fn remove_favorite(self: &Library, key: &str) -> Result<()>;
        fn favorites(self: &Library) -> Result<Vec<Track>>;
        fn is_favorite(self: &Library, key: &str) -> Result<bool>;
        fn play_favorite(self: &mut Library, key: &str) -> Result<FavoritePlayback>;
        fn play_all_favorites(self: &mut Library) -> Result<FavoritePlayback>;
        fn sync_sources(self: &mut Library);
        fn play_songs(self: &mut Library, tracks: &[Track]) -> Result<FavoritePlayback>;
        fn play_recent(self: &mut Library, key: &str) -> Result<FavoritePlayback>;
        fn recent(self: &Library) -> Result<Vec<Track>>;
        fn restore(self: &Library) -> Result<Vec<QueueItem>>;
        fn restored_volume(self: &Library) -> Result<f32>;
        fn play_order(self: &Library) -> u8;
        fn set_play_order(self: &mut Library, code: u8) -> Result<()>;
        fn set_progress(self: &mut Library, session: u64, ms: u64) -> Result<()>;
        fn save_seek(self: &mut Library, session: u64, ms: u64) -> Result<()>;
        fn set_volume(self: &Library, volume: f32) -> Result<()>;

        // 阶段 4：音源插件
        fn database_backup(self: &Library) -> Result<String>;
        fn providers(self: &Library) -> Result<Vec<ProviderStatus>>;
        fn set_provider_enabled(self: &mut Library, id: &str, enabled: bool) -> Result<()>;
        fn preferred_name_provider(self: &Library) -> Result<String>;
        fn set_preferred_name_provider(self: &Library, id: &str) -> Result<()>;
        fn playable_only(self: &Library) -> bool;
        fn set_playable_only(self: &Library, enabled: bool) -> Result<()>;
        fn curated_mode(self: &Library) -> Result<String>;
        fn set_curated_mode(self: &Library, mode: &str) -> Result<()>;
    }
}

pub struct Library {
    inner: Engine,
}

fn new_library(data_dir: &str) -> Result<Box<Library>, Error> {
    Ok(Box::new(Library { inner: Engine::new(data_dir)? }))
}

fn cancel_pending_recovery() { engine::cancel_pending_recovery(); }

fn recovery_generation() -> u64 { engine::recovery_generation() }

fn parse_key(key: &str) -> Result<TrackKey, Error> {
    TrackKey::parse(key).ok_or_else(|| Error::Internal(format!("无效的资源键：{key}")))
}

fn to_ffi_track(track: &Track) -> ffi::Track {
    ffi::Track {
        provider: track.key.provider.clone(),
        source_id: track.key.source_id.clone(),
        title: track.title.clone(),
        artist: track.artist.clone(),
        cover: track.cover.clone(),
        album: track.album.clone().unwrap_or_default(),
        duration_ms: track.duration_ms.unwrap_or(0),
    }
}

fn to_ffi_queue(items: &[session::QueueItem]) -> Vec<ffi::QueueItem> {
    items
        .iter()
        .map(|item| ffi::QueueItem { entry_id: item.entry_id, track: to_ffi_track(&item.track) })
        .collect()
}

fn to_ffi_playback(view: &PlaybackView) -> ffi::Playback {
    let state = match view.state {
        PlayState::Idle => "idle",
        PlayState::Loading => "loading",
        PlayState::Playing => "playing",
        PlayState::Paused => "paused",
        PlayState::Failed => "failed",
    };
    let track = view.track.as_ref();
    let (title, artist, cover, album, duration_ms) = track
        .map(|t| (t.title.clone(), t.artist.clone(), t.cover.clone(), t.album.clone().unwrap_or_default(), t.duration_ms.unwrap_or(0)))
        .unwrap_or_default();
    // B 站专属字段只在当前曲目是 B 站视频时填值。
    let episode = track.and_then(|t| bilibili::episode(&t.key));
    ffi::Playback {
        state: state.into(),
        session: view.session,
        entry_id: view.entry_id.unwrap_or(0),
        provider: track.map(|t| t.key.provider.clone()).unwrap_or_default(),
        source_id: track.map(|t| t.key.source_id.clone()).unwrap_or_default(),
        title,
        artist,
        cover,
        album,
        duration_ms,
        cid: episode.as_ref().map(|(_, cid)| *cid).unwrap_or(0),
        bvid: episode.map(|(bvid, _)| bvid).unwrap_or_default(),
        source: view.source.clone(),
        message: view.message.clone(),
        resume_ms: view.resume_ms,
        first_cid: view.first_cid,
        queue_changed: view.queue_changed,
        has_next: view.has_next,
        has_previous: view.has_previous,
        recovering: view.recovering,
        recovery_remaining_ms: view.recovery_remaining_ms,
    }
}

fn to_ffi_snapshot(s: &engine::QueueSnapshot) -> ffi::QueueSnapshot {
    ffi::QueueSnapshot {
        duplicate_count: s.duplicate_count,
        queue: to_ffi_queue(&s.queue),
        stop: s.stop,
        clear_current: s.clear_current,
        has_next: s.has_next,
        has_previous: s.has_previous,
    }
}

/// B 站视频搜索/推荐结果的跨端形态：资源 ID 即 BV 号，可收藏键为「BV:0」（未指定分 P）。
fn video_rows(items: Vec<search::Item>) -> Vec<ffi::SearchItem> {
    items.into_iter().map(|row| {
        let key = TrackKey::new(provider::ids::BILIBILI, bilibili::episode_id(&row.bvid, 0)).to_string();
        ffi::SearchItem {
            rank: 0,
            provider: provider::ids::BILIBILI.to_owned(),
            kind: ResourceKind::Video.code(),
            key,
            id: row.bvid,
            title: row.title,
            author: row.author,
            cover: row.cover,
            duration: row.duration,
        }
    }).collect()
}

/// 把通用搜索结果转成跨端形态。B 站视频资源 ID 即 BV 号；其余来源原样透传。
fn video_rows_from(page: provider::SearchPage) -> Vec<ffi::SearchItem> {
    page.items.into_iter().map(|row| {
        // 视频结果在用户选集前不能收藏到具体分 P，用「BV:0」表示整部视频；单曲直接用资源键。
        let key = if let Some(track) = &row.track {
            track.to_string()
        } else if row.provider == provider::ids::BILIBILI {
            TrackKey::new(&row.provider, bilibili::episode_id(&row.id, 0)).to_string()
        } else {
            String::new()
        };
        ffi::SearchItem {
            rank: 0,
            provider: row.provider.clone(),
            kind: row.kind.code(),
            id: row.id.clone(),
            key,
            title: row.title,
            author: row.subtitle,
            cover: row.cover,
            duration: row.duration,
        }
    }).collect()
}

pub fn to_ffi_status(status: provider::ProviderStatus) -> ffi::ProviderStatus {
    let account = match status.account {
        AccountState::SignedOut => 0,
        AccountState::SigningIn => 1,
        AccountState::SignedIn => 2,
        AccountState::Expired => 3,
    };
    ffi::ProviderStatus {
        id: status.info.id.to_owned(),
        name: status.info.name.to_owned(),
        description: status.info.description.to_owned(),
        enabled: status.enabled,
        signed_in: account == 2,
        active: status.active(),
        account,
        notice: status.notice,
        capabilities: status.info.capabilities.iter().map(|capability| capability.code()).collect(),
    }
}

fn account_state_label(state: &AccountState) -> String {
    match state {
        AccountState::SignedOut => "未登录".into(),
        AccountState::SigningIn => "登录中…".into(),
        AccountState::SignedIn => String::new(),
        AccountState::Expired => "登录已过期".into(),
    }
}

#[derive(Clone, Default)]
struct DiscoverySession(std::sync::Arc<std::sync::Mutex<Option<reqwest::header::HeaderValue>>>);

fn new_discovery_session() -> Box<DiscoverySession> { Box::default() }

/// Owned by the search worker; it never accesses playback state or SQLite.
pub struct VideoSearch {
    runtime: tokio::runtime::Runtime,
    client: reqwest::Client,
    initialized: bool,
    account: bili::BiliSession,
    catalog: provider::catalog::Catalog,
    discovery_session: DiscoverySession,
    providers: provider::ProviderRegistry,
    /// 当前登录账号的昵称，供账号页与首页问候使用；凭证不在这里。
    nickname: String,
}

pub fn new_video_search() -> Result<Box<VideoSearch>, Error> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()
        .map_err(|e| Error::Internal(e.to_string()))?;
    Ok(Box::new(VideoSearch {
        runtime,
        client: search::client()?,
        initialized: false,
        account: bili::BiliSession::new()?,
        catalog: Default::default(),
        discovery_session: DiscoverySession::default(),
        providers: provider::ProviderRegistry::builtin(),
        nickname: String::new(),
    }))
}

impl VideoSearch {
    fn share_discovery_session(&mut self, session: &DiscoverySession) { self.discovery_session = session.clone(); }

    fn publish_discovery_session(&self) {
        if let Ok(mut cookie) = self.discovery_session.0.lock() { *cookie = self.account.cookie().cloned(); }
    }

    /// 账号状态变化后同步到共享注册表：发现、搜索、推荐据此决定是否请求 B 站。
    fn note_account(&mut self, state: AccountState, nickname: Option<String>) {
        if let Some(nickname) = nickname { self.nickname = nickname; }
        self.providers.set_account(provider::ids::BILIBILI, state);
    }

    /// 在线内容（发现、搜索、推荐）只对已启用且已登录的来源发起请求。
    fn require_active(&self, id: &str) -> Result<(), Error> {
        self.providers.require(id, provider::Capability::Recommendation)
    }

    /// 首次请求前先访问一次主站，触发风控所需的 Cookie（client 启用了 cookie_store）。
    fn warm_up(&mut self) -> Result<(), Error> {
        if self.initialized { return Ok(()); }
        self.runtime.block_on(async {
            search::checked(self.client.get(source::REFERER).send().await).map(|_| ())
        })?;
        self.initialized = true;
        Ok(())
    }

    /// B 站接口的同步传输（调用前须已完成预热）。
    fn get(&self, path: &str, params: &[(&str, &str)]) -> Result<String, Error> {
        self.runtime.block_on(async {
            let response = search::checked(
                self.client.get(format!("{}{path}", source::API))
                    .header(reqwest::header::REFERER, source::REFERER)
                    .query(params)
                    .send().await,
            )?;
            response.text().await.map_err(|e| Error::Network(e.without_url().to_string()))
        })
    }

    pub fn music_login(&mut self, id: &str, attempt: u64) -> Result<String, Error> {
        self.runtime.block_on(self.catalog.begin(id, attempt, &self.providers))
    }
    pub fn authorization_url(&self, attempt: u64) -> Option<String> {
        self.catalog.authorization_url(attempt)
    }
    pub fn music_poll(&mut self, attempt: u64) -> Result<String, Error> {
        self.runtime.block_on(self.catalog.poll(attempt, &self.providers))
    }
    pub fn music_commit(&mut self, attempt: u64) -> Result<String, Error> {
        self.runtime.block_on(self.catalog.commit(attempt, &self.providers))
    }
    // 仅用于匹配本机上次的缓存，不改变平台登录状态，也不向界面传递凭证。
    fn cache_tag(&self, id: &str) -> String {
        if !provider::is_builtin(id) || !self.providers.is_enabled(id) || self.providers.account(id) == AccountState::Expired { return String::new(); }
        let Ok(Some(saved)) = credentials::load(id) else { return String::new() };
        Self::saved_cache_tag(id, saved.as_bytes())
    }

    pub fn saved_cache_tag(id: &str, bytes: &[u8]) -> String {
        use ring::digest::{digest, SHA256};
        let Ok(saved) = std::str::from_utf8(bytes) else { return String::new(); };
        let valid = if id == bilibili::ID {
            bili::session_header(saved).is_some()
        } else {
            provider::catalog::usable_session(id, saved)
        };
        if !valid { return String::new(); }
        digest(&SHA256, saved.as_bytes()).as_ref().iter().map(|b| format!("{b:02x}")).collect()
    }

    pub fn provider_session(&self, id: &str) -> Result<Vec<u8>, Error> {
        if id == bilibili::ID { self.session_bytes() } else { self.providers.export_session(id) }
    }

    pub fn restore_provider(&mut self, id:&str, bytes:&[u8]) -> Result<bool, Error> {
        if !self.providers.is_enabled(id) { return Ok(false); }
        if id == bilibili::ID { return self.restore_session(bytes).map(|name| !name.is_empty()); }
        self.runtime.block_on(self.catalog.restore_saved(id, bytes, &self.providers))
    }

    pub fn music_restore(&mut self, id: &str) -> Result<bool, Error> {
        self.runtime.block_on(self.catalog.restore(id, &self.providers))
    }
    pub fn music_logout(&mut self, id: &str) -> Result<(), Error> {
        self.catalog.logout(id, &self.providers)
    }
    /// 移动端只传展示中的推荐歌手，不需要知道桌面端的请求序列化格式。
    pub fn live_videos(&self, id: &str, artists: &[String], round: u32) -> Result<Vec<ffi::SearchItem>, Error> {
        let songs: Vec<_> = artists.iter().take(6)
            .map(|artist| serde_json::json!({"artist":artist, "title":""})).collect();
        let key = serde_json::json!({"songs":songs, "round":round}).to_string();
        self.music_browse(id, if id == bilibili::ID { "live" } else { "liveVideos" }, &key)
    }

    pub fn artist_cards(&self, id: &str, names: &[String]) -> Result<Vec<ffi::SearchItem>, Error> {
        self.music_browse(id, "artists", &serde_json::json!(names).to_string())
    }

    pub fn performances(&self, id:&str, artists: &[String], titles:&[String], round:u32, video:bool) -> Result<Vec<ffi::SearchItem>,Error> {
        let songs:Vec<_> = artists.iter().zip(titles).take(6)
            .map(|(artist,title)|serde_json::json!({"artist":artist,"title":title})).collect();
        let key=serde_json::json!({"songs":songs,"round":round}).to_string();
        self.music_browse(id, if video && id != bilibili::ID {"liveVideos"} else {"live"},&key)
    }

    pub fn music_browse(&self, id: &str, kind: &str, key: &str) -> Result<Vec<ffi::SearchItem>, Error> {
        if kind == "live" && id == bilibili::ID {
            self.require_active(id)?;
            return self.runtime.block_on(discovery::live_for_artists(key)).map(video_rows);
        }
        self.runtime.block_on(self.catalog.browse(id, kind, key, &self.providers))
    }

    pub fn search_videos(&mut self, keyword: &str, page: u32) -> Result<ffi::SearchPage, Error> {
        self.search_provider(keyword, page, "")
    }

    pub fn search_provider(&mut self, keyword: &str, page: u32, scope: &str) -> Result<ffi::SearchPage, Error> {
        if !scope.is_empty() { self.providers.require(scope, provider::Capability::Search)?; }
        let keyword = keyword.trim().to_owned();
        if keyword.is_empty() || keyword.chars().count() > 100 || page == 0 { return Err(Error::InvalidInput); }
        let request = provider::SearchRequest { keyword, kinds: Vec::new(), page };
        let mut groups = Vec::new();
        let mut has_more = false;
        let mut last_error = None;
        let mut succeeded = false;
        for plugin in self.providers.active() {
            if !scope.is_empty() && plugin.info().id != scope { continue; }
            if !plugin.info().has(provider::Capability::Search) { continue; }
            let result = if plugin.info().id == bilibili::ID {
                self.warm_up().and_then(|_| plugin.search(&request, &|p, q| self.get(p, q))).map(|page| ffi::SearchPage { has_more: page.has_more, items: video_rows_from(page) })
            } else {
                self.runtime.block_on(self.catalog.search(plugin.info().id, &request.keyword, page, &self.providers))
            };
            match result {
                Ok(result) => {
                    succeeded = true;
                    has_more |= result.has_more;
                    groups.push(result.items.into_iter());
                }
                Err(err) => last_error = Some(err),
            }
        }
        if !succeeded { return Err(last_error.unwrap_or_else(|| Error::LoginRequired("可用音源".into()))); }
        let mut items = Vec::new();
        for _ in 0..groups.iter().map(ExactSizeIterator::len).max().unwrap_or(0) {
            items.extend(groups.iter_mut().filter_map(Iterator::next));
        }
        Ok(ffi::SearchPage { items, has_more })
    }

    pub fn accounts(&self, preferred: &str) -> Result<Vec<ffi::AccountRow>, Error> {
        let active = self.providers.active();
        let primary = active.iter().find(|p| p.info().id == preferred).or_else(|| active.first());
        Ok(self.providers.status().into_iter().map(|status| {
            let signed_in = status.account == AccountState::SignedIn;
            let (name, avatar) = if status.info.id == provider::ids::BILIBILI && signed_in {
                (self.nickname.clone(), self.account.account_face())
            } else if signed_in {
                self.catalog.profile(status.info.id).cloned().unwrap_or_else(|| (status.info.name.to_owned(), String::new()))
            } else { (String::new(), String::new()) };
            ffi::AccountRow {
                provider: status.info.id.to_owned(),
                name,
                avatar,
                membership: self.providers.membership_label(status.info.id),
                state: account_state_label(&status.account),
                preferred: primary.is_some_and(|p| p.info().id == status.info.id),
            }
        }).collect())
    }

    pub fn music_lyrics(&self, key: &str) -> Result<ffi::Subtitles, Error> {
        self.runtime.block_on(self.providers.song_lyrics(&parse_key(key)?))
    }

    pub fn subtitles(&self, bvid: &str, cid: u64) -> Result<ffi::Subtitles, Error> {
        self.providers.require(bilibili::ID, provider::Capability::Lyrics)?;
        self.runtime.block_on(lyrics::subtitles(&self.account, bvid, cid))
    }

    pub fn generate_login(&mut self, attempt: u64) -> Result<ffi::LoginQr, Error> {
        if !self.providers.is_enabled(bilibili::ID) { return Err(Error::ProviderDisabled("哔哩哔哩".into())); }
        self.note_account(AccountState::SigningIn, None);
        let result = self.runtime.block_on(self.account.generate_login(attempt));
        if result.is_err() { self.cancel_login(attempt); }
        result
    }
    pub fn poll_login(&mut self, attempt: u64) -> Result<String, Error> {
        let status = self.runtime.block_on(self.account.poll_login(attempt));
        if status.is_err() || matches!(status.as_deref(), Ok("expired")) {
            self.cancel_login(attempt);
        }
        status
    }
    pub fn commit_login(&mut self, attempt: u64) -> Result<ffi::LoginAccount, Error> {
        let result = self.account.commit_login(attempt);
        self.publish_discovery_session();
        match &result {
            Ok(account) => self.note_account(AccountState::SignedIn, Some(account.name.clone())),
            Err(_) => self.cancel_login(attempt),
        }
        result
    }
    /// Hand the session to the platform credential store, never to UI state.
    pub fn session_bytes(&self) -> Result<Vec<u8>, Error> {
        self.account.cookie().map(|value| value.as_bytes().to_vec()).ok_or(Error::NoData)
    }

    pub fn restore_session(&mut self, saved: &[u8]) -> Result<String, Error> {
        let saved = std::str::from_utf8(saved).map_err(|_| Error::InvalidInput)?;
        self.note_account(AccountState::SigningIn, None);
        let result = self.runtime.block_on(self.account.restore_session(saved));
        self.publish_discovery_session();
        self.note_account(if result.as_ref().is_ok_and(|name| !name.is_empty()) { AccountState::SignedIn } else { AccountState::SignedOut }, result.as_ref().ok().cloned());
        result
    }

    fn restore_login(&mut self) -> Result<String, Error> {
        if !self.providers.is_enabled(bilibili::ID) { return Ok(String::new()); }
        self.note_account(AccountState::SigningIn, None);
        let result = self.runtime.block_on(self.account.restore_login());
        self.publish_discovery_session();
        match &result {
            Ok(name) if !name.is_empty() => self.note_account(AccountState::SignedIn, Some(name.clone())),
            _ => self.note_account(AccountState::SignedOut, None),
        }
        result
    }
    pub fn account_face(&self) -> String { self.account.account_face() }
    pub fn cancel_login(&mut self, attempt: u64) {
        self.catalog.cancel(attempt, &self.providers);
        self.account.cancel_login(attempt);
        if self.account.cookie().is_none() { self.note_account(AccountState::SignedOut, None); }
    }
    pub fn sign_out(&mut self) -> Result<(), Error> {
        self.account.sign_out()?;
        self.publish_discovery_session();
        self.nickname.clear();
        self.note_account(AccountState::SignedOut, None);
        Ok(())
    }
    pub fn comments(&mut self, bvid: &str, page: u32, root: u64) -> Result<ffi::CommentPage, Error> {
        self.providers.require(bilibili::ID, provider::Capability::Comments)?;
        self.runtime.block_on(self.account.comments(bvid, page, root))
    }

    /// 音乐发现：只对已登录且启用的 B 站发起请求；退出登录后不再刷新推荐。
    pub fn discover(&self, seed: &str) -> Result<Vec<ffi::SearchItem>, Error> {
        self.require_active(provider::ids::BILIBILI)?;
        let cookie = self.discovery_session.0.lock().ok().and_then(|value| value.clone());
        self.runtime
            .block_on(discovery::fetch(&self.client, cookie.as_ref(), seed))
            .map(video_rows)
    }
    pub fn discover_artists(&self, seed: &str) -> Result<Vec<ffi::Artist>, Error> {
        self.require_active(provider::ids::BILIBILI)?;
        // The isolated artist worker uses public recommendations, never account credentials.
        self.runtime.block_on(discovery::discover_artists(&self.client, None, seed))
            .map(|rows| {
                rows.into_iter()
                    .map(|artist| ffi::Artist { name: artist.name, tag: artist.tag })
                    .collect()
            })
    }
    pub fn dash_preview(&self, bvid: &str, cid: u64) -> Result<Vec<String>, Error> {
        self.providers.require(bilibili::ID, provider::Capability::Video)?;
        if !input::is_bvid(bvid) || cid == 0 { return Err(Error::InvalidInput); }
        let data = self.runtime.block_on(self.account.api("/x/player/playurl", &[
            ("bvid", bvid), ("cid", &cid.to_string()), ("fnval", "16"), ("qn", "32"),
        ]))?;
        Ok(source::select_dash_video(&data)?.into_iter().map(Into::into).collect())
    }

    pub fn preview_source(&self, bvid: &str, cid: u64) -> Result<String, Error> {
        self.providers.require(bilibili::ID, provider::Capability::Video)?;
        if !input::is_bvid(bvid) || cid == 0 { return Err(Error::InvalidInput); }
        let data = self.runtime.block_on(self.account.api("/x/player/playurl", &[
            ("bvid", bvid), ("cid", &cid.to_string()), ("fnval", "1"), ("platform", "html5"),
            ("high_quality", "1"), ("qn", "64"),
        ]))?;
        Ok(source::select_video(&data)?.into())
    }
}

pub use ffi::{AccountRow, ProviderStatus, SearchItem, Subtitles, UpdateInfo};
use update::{check_update, download_update};
use home::select_feed;

fn starter_picks() -> Vec<ffi::SearchItem> {
    video_rows(discovery::starter_picks())
}

fn starter_artists() -> Vec<ffi::Artist> {
    discovery::starter_artists()
        .into_iter()
        .map(|artist| ffi::Artist { name: artist.name, tag: artist.tag })
        .collect()
}

impl Library {
    fn publish_preview(&mut self, bvid: &str, cid: u64, source: &str) -> Result<String, Error> {
        self.inner.publish_preview(bvid, cid, source)
    }
    fn clear_preview(&mut self) { self.inner.clear_preview(); }
    fn open(&mut self, input: &str) -> Result<ffi::QueueSnapshot, Error> {
        Ok(to_ffi_snapshot(&self.inner.open(input)?))
    }
    fn video_parts(&self, input: &str) -> Result<ffi::VideoParts, Error> {
        let (meta, parts) = self.inner.video_parts(input)?;
        Ok(ffi::VideoParts {
            title: meta.title,
            artist: meta.artist,
            cover: meta.cover,
            parts: parts.into_iter().map(|part| ffi::VideoPart {
                cid: part.cid, name: part.name, duration_secs: part.duration_secs,
            }).collect(),
        })
    }
    fn enqueue_video(&mut self, input: &str) -> Result<ffi::VideoQueue, Error> {
        let (snapshot, first_entry_id) = self.inner.enqueue_video(input)?;
        Ok(ffi::VideoQueue { snapshot: to_ffi_snapshot(&snapshot), first_entry_id })
    }
    fn play(&mut self, entry_id: u64) -> Result<ffi::Playback, Error> {
        Ok(to_ffi_playback(&self.inner.play(entry_id)?))
    }
    fn retry(&mut self) -> Result<ffi::Playback, Error> {
        Ok(to_ffi_playback(&self.inner.retry()?))
    }
    fn report_ready(&mut self, session: u64) -> Result<ffi::Playback, Error> {
        Ok(to_ffi_playback(&self.inner.ready(session)?))
    }
    fn report_failure(&mut self, session: u64, kind: u8, reason: &str, position_ms: u64, generation: u64) -> Result<ffi::Playback, Error> {
        let kind = FailureKind::from_code(kind).ok_or_else(|| Error::Internal("未知的播放器错误类别".into()))?;
        Ok(to_ffi_playback(&self.inner.report_failure(session, kind, reason, position_ms, generation)?))
    }
    fn report_pause(&mut self, session: u64, paused: bool) -> Result<ffi::Playback, Error> {
        Ok(to_ffi_playback(&self.inner.pause(session, paused)?))
    }
    fn report_ended(&mut self, session: u64, position_ms: u64, duration_ms: u64, generation: u64) -> Result<ffi::Playback, Error> {
        Ok(to_ffi_playback(&self.inner.ended_at(session, position_ms, duration_ms, generation)?))
    }
    fn queue(&self) -> Result<Vec<ffi::QueueItem>, Error> {
        Ok(to_ffi_queue(&self.inner.queue()?))
    }
    fn queue_snapshot(&self) -> Result<ffi::QueueSnapshot, Error> {
        Ok(to_ffi_snapshot(&self.inner.queue_snapshot()?))
    }
    fn next(&mut self) -> Result<ffi::Playback, Error> {
        Ok(to_ffi_playback(&self.inner.next()?))
    }
    fn previous(&mut self) -> Result<ffi::Playback, Error> {
        Ok(to_ffi_playback(&self.inner.previous()?))
    }
    fn remove(&mut self, entry_id: u64) -> Result<ffi::QueueSnapshot, Error> {
        Ok(to_ffi_snapshot(&self.inner.remove(entry_id)?))
    }
    fn remove_duplicates(&mut self) -> Result<ffi::QueueSnapshot, Error> {
        Ok(to_ffi_snapshot(&self.inner.remove_duplicates()?))
    }
    fn playback(&self) -> Result<ffi::Playback, Error> {
        Ok(to_ffi_playback(&self.inner.playback()?))
    }
    fn has_next(&self) -> Result<bool, Error> { self.inner.has_next() }
    fn has_previous(&self) -> Result<bool, Error> { self.inner.has_previous() }
    fn save_playlist(&self, name: &str) -> Result<i64, Error> {
        self.inner.save_playlist(name)
    }
    fn playlists(&self) -> Result<Vec<ffi::Playlist>, Error> {
        Ok(self.inner.playlists()?.into_iter().map(|p| ffi::Playlist {
            id: p.id,
            name: p.name,
            count: p.count as u64,
        }).collect())
    }
    fn load_playlist(&mut self, id: i64) -> Result<ffi::QueueSnapshot, Error> {
        Ok(to_ffi_snapshot(&self.inner.load_playlist(id)?))
    }
    fn delete_playlist(&self, id: i64) -> Result<(), Error> {
        self.inner.delete_playlist(id)
    }
    fn add_favorite(&self, track: &ffi::Track) -> Result<(), Error> {
        self.inner.add_favorite(&core_track(track))
    }
    fn remove_favorite(&self, key: &str) -> Result<(), Error> { self.inner.remove_favorite(&parse_key(key)?) }
    fn favorites(&self) -> Result<Vec<ffi::Track>, Error> {
        Ok(self.inner.favorites()?.iter().map(to_ffi_track).collect())
    }
    fn is_favorite(&self, key: &str) -> Result<bool, Error> { self.inner.is_favorite(&parse_key(key)?) }
    fn play_favorite(&mut self, key: &str) -> Result<ffi::FavoritePlayback, Error> {
        let (snapshot, playback) = self.inner.play_favorite(&parse_key(key)?)?;
        Ok(ffi::FavoritePlayback { snapshot: to_ffi_snapshot(&snapshot), playback: to_ffi_playback(&playback) })
    }
    fn play_all_favorites(&mut self) -> Result<ffi::FavoritePlayback, Error> {
        let (snapshot, playback) = self.inner.play_all_favorites()?;
        Ok(ffi::FavoritePlayback { snapshot: to_ffi_snapshot(&snapshot), playback: to_ffi_playback(&playback) })
    }
    fn sync_sources(&mut self) { self.inner.sync_sources(); }
    fn play_songs(&mut self, tracks: &[ffi::Track]) -> Result<ffi::FavoritePlayback, Error> {
        let (snapshot, playback) = self.inner.play_songs(tracks.iter().map(core_track).collect())?;
        Ok(ffi::FavoritePlayback { snapshot: to_ffi_snapshot(&snapshot), playback: to_ffi_playback(&playback) })
    }
    fn play_recent(&mut self, key: &str) -> Result<ffi::FavoritePlayback, Error> {
        let (snapshot, playback) = self.inner.play_recent(&parse_key(key)?)?;
        Ok(ffi::FavoritePlayback { snapshot: to_ffi_snapshot(&snapshot), playback: to_ffi_playback(&playback) })
    }
    fn recent(&self) -> Result<Vec<ffi::Track>, Error> {
        Ok(self.inner.recent(store::RECENT_LIMIT)?.iter().map(to_ffi_track).collect())
    }
    fn restore(&self) -> Result<Vec<ffi::QueueItem>, Error> {
        Ok(to_ffi_queue(&self.inner.restore()?))
    }
    fn restored_volume(&self) -> Result<f32, Error> {
        self.inner.restored_volume()
    }
    fn play_order(&self) -> u8 { self.inner.play_order() as u8 }

    fn set_play_order(&mut self, code: u8) -> Result<(), Error> {
        let order = PlayOrder::from_code(code).ok_or_else(|| Error::Internal("未知的播放顺序".into()))?;
        self.inner.set_play_order(order)
    }
    fn save_seek(&mut self, session: u64, ms: u64) -> Result<(), Error> {
        self.inner.save_seek(session, ms)
    }
    fn set_progress(&mut self, session: u64, ms: u64) -> Result<(), Error> {
        self.inner.set_progress(session, ms)
    }
    fn set_volume(&self, volume: f32) -> Result<(), Error> {
        self.inner.set_volume(volume)
    }
    fn database_backup(&self) -> Result<String, Error> { Ok(self.inner.database_backup().unwrap_or_default()) }
    fn providers(&self) -> Result<Vec<ffi::ProviderStatus>, Error> {
        Ok(self.inner.providers().into_iter().map(to_ffi_status).collect())
    }
    fn set_provider_enabled(&mut self, id: &str, enabled: bool) -> Result<(), Error> {
        self.inner.set_provider_enabled(id, enabled)
    }
    fn preferred_name_provider(&self) -> Result<String, Error> { self.inner.preferred_name_provider() }
    fn set_preferred_name_provider(&self, id: &str) -> Result<(), Error> { self.inner.set_preferred_name_provider(id) }
    fn playable_only(&self) -> bool { self.inner.playable_only() }
    fn set_playable_only(&self, enabled: bool) -> Result<(), Error> { self.inner.set_playable_only(enabled) }
    fn curated_mode(&self) -> Result<String, Error> { self.inner.curated_mode() }
    fn set_curated_mode(&self, mode: &str) -> Result<(), Error> { self.inner.set_curated_mode(mode) }
}

/// 跨端 Track 回到统一模型。空专辑与 0 时长回到 None。
fn core_track(track: &ffi::Track) -> Track {
    Track {
        key: TrackKey { provider: track.provider.clone(), source_id: track.source_id.clone() },
        title: track.title.clone(),
        artist: track.artist.clone(),
        cover: track.cover.clone(),
        album: (!track.album.is_empty()).then(|| track.album.clone()),
        duration_ms: (track.duration_ms > 0).then_some(track.duration_ms),
    }
}

#[cfg(test)]
mod provider_access_tests {
    use super::*;

    #[test]
    fn signed_out_access_stops_before_search_warmup_or_discovery() {
        let mut client = new_video_search().unwrap();
        assert!(matches!(client.search_videos("test", 1), Err(Error::LoginRequired(_))));
        assert!(!client.initialized);
        assert!(matches!(client.discover(""), Err(Error::LoginRequired(_))));
        assert!(matches!(client.discover_artists(""), Err(Error::LoginRequired(_))));
        assert!(matches!(client.comments("BV1na4y1V7so", 1, 0), Err(Error::LoginRequired(_))));
        client.providers.set_enabled(bilibili::ID, false);
        assert!(matches!(client.discover(""), Err(Error::ProviderDisabled(_))));
    }
}
