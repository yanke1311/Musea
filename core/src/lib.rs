//! 幕声 Musea 的 Rust 业务核心。
//! 模块职责：input（输入解析）/ source（来源解析）/ media（媒体转发）/
//! session（队列与会话状态机）/ store（本地存储）/ engine（编排）。
//! cxx 桥只做类型转换，不放业务规则。
//! discovery/engine/error/search/session 对外公开，供 bindings/android 的 UniFFI 层复用；
//! 其余模块仍只在 crate 内可见。

mod bili;
pub mod discovery;
pub mod home;
pub mod update;
pub mod engine;
pub mod error;
mod input;
mod media;
mod lyrics;
pub mod search;
pub mod session;
mod source;
mod store;

use engine::{Engine, FailureKind, PlaybackView};
use error::Error;
use session::{PlayOrder, PlayState, Track};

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

    struct HomeBatch {
        ids: Vec<String>,
        recent: Vec<String>,
        heroes: Vec<String>,
    }

    struct HomeCandidate {
        id: String,
        title: String,
        bundled: bool,
        personal: bool,
    }

    struct Track {
        bvid: String,
        cid: u64,
        title: String,
        artist: String,
        cover: String,
    }

    struct QueueItem {
        entry_id: u64,
        track: Track,
    }

    struct Playback {
        state: String,
        session: u64,
        entry_id: u64,
        cid: u64,
        bvid: String,
        title: String,
        artist: String,
        cover: String,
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

    struct SearchItem {
        bvid: String,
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
        fn search_videos(self: &mut VideoSearch, keyword: &str, page: u32) -> Result<SearchPage>;
        fn check_update(current: &str, platform: &str, endpoint: &str) -> Result<UpdateInfo>;
        fn download_update(info: &UpdateInfo, path: &str, endpoint: &str) -> Result<()>;
        fn home_batch(rows: Vec<HomeCandidate>, recent: Vec<String>, heroes: Vec<String>, current: Vec<String>) -> HomeBatch;
        fn starter_picks() -> Vec<SearchItem>;
        fn subtitles(self: &VideoSearch, bvid: &str, cid: u64) -> Result<Subtitles>;
        fn generate_login(self: &mut VideoSearch, attempt: u64) -> Result<LoginQr>;
        fn poll_login(self: &mut VideoSearch, attempt: u64) -> Result<String>;
        fn commit_login(self: &mut VideoSearch, attempt: u64) -> Result<LoginAccount>;
        fn restore_login(self: &mut VideoSearch) -> Result<String>;
        fn account_face(self: &VideoSearch) -> String;
        fn cancel_login(self: &mut VideoSearch, attempt: u64);
        fn sign_out(self: &mut VideoSearch) -> Result<()>;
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
        fn remove_favorite(self: &Library, bvid: &str, cid: u64) -> Result<()>;
        fn favorites(self: &Library) -> Result<Vec<Track>>;
        fn is_favorite(self: &Library, bvid: &str, cid: u64) -> Result<bool>;
        fn play_favorite(self: &mut Library, bvid: &str, cid: u64) -> Result<FavoritePlayback>;
        fn play_all_favorites(self: &mut Library) -> Result<FavoritePlayback>;
        fn restore(self: &Library) -> Result<Vec<QueueItem>>;
        fn restored_volume(self: &Library) -> Result<f32>;
        fn play_order(self: &Library) -> u8;
        fn set_play_order(self: &mut Library, code: u8) -> Result<()>;
        fn set_progress(self: &mut Library, session: u64, ms: u64) -> Result<()>;
        fn save_seek(self: &mut Library, session: u64, ms: u64) -> Result<()>;
        fn set_volume(self: &Library, volume: f32) -> Result<()>;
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

fn to_ffi_track(track: &Track) -> ffi::Track {
    ffi::Track {
        bvid: track.bvid.clone(),
        cid: track.cid,
        title: track.title.clone(),
        artist: track.artist.clone(),
        cover: track.cover.clone(),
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
    let (title, artist, cover) = view
        .track
        .as_ref()
        .map(|t| (t.title.clone(), t.artist.clone(), t.cover.clone()))
        .unwrap_or_default();
    ffi::Playback {
        state: state.into(),
        session: view.session,
        entry_id: view.entry_id.unwrap_or(0),
        cid: view.track.as_ref().map_or(0, |track| track.cid),
        bvid: view.track.as_ref().map(|t| t.bvid.clone()).unwrap_or_default(),
        title,
        artist,
        cover,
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

#[derive(Clone, Default)]
struct DiscoverySession(std::sync::Arc<std::sync::Mutex<Option<reqwest::header::HeaderValue>>>);

fn new_discovery_session() -> Box<DiscoverySession> { Box::default() }

/// Owned by the search worker; it never accesses playback state or SQLite.
pub struct VideoSearch {
    runtime: tokio::runtime::Runtime,
    client: reqwest::Client,
    initialized: bool,
    account: bili::BiliSession,
    discovery_session: DiscoverySession,
}

pub fn new_video_search() -> Result<Box<VideoSearch>, Error> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()
        .map_err(|e| Error::Internal(e.to_string()))?;
    Ok(Box::new(VideoSearch { runtime, client: search::client()?, initialized: false, account: bili::BiliSession::new()?, discovery_session: DiscoverySession::default() }))
}

impl VideoSearch {
    fn share_discovery_session(&mut self, session: &DiscoverySession) { self.discovery_session = session.clone(); }

    fn publish_discovery_session(&self) {
        if let Ok(mut cookie) = self.discovery_session.0.lock() { *cookie = self.account.cookie().cloned(); }
    }

    pub fn search_videos(&mut self, keyword: &str, page: u32) -> Result<ffi::SearchPage, Error> {
        let result = self.runtime.block_on(search::fetch(&self.client, &mut self.initialized, keyword, page))?;
        Ok(ffi::SearchPage {
            items: video_rows(result.items),
            has_more: result.has_more,
        })
    }
    pub fn subtitles(&self, bvid: &str, cid: u64) -> Result<ffi::Subtitles, Error> {
        self.runtime.block_on(lyrics::subtitles(&self.account, bvid, cid))
    }

    pub fn generate_login(&mut self, attempt: u64) -> Result<ffi::LoginQr, Error> {
        self.runtime.block_on(self.account.generate_login(attempt))
    }
    pub fn poll_login(&mut self, attempt: u64) -> Result<String, Error> {
        self.runtime.block_on(self.account.poll_login(attempt))
    }
    pub fn commit_login(&mut self, attempt: u64) -> Result<ffi::LoginAccount, Error> {
        let result = self.account.commit_login(attempt);
        self.publish_discovery_session();
        result
    }
    /// Hand the session to the platform credential store, never to UI state.
    pub fn session_bytes(&self) -> Result<Vec<u8>, Error> {
        self.account.cookie().map(|value| value.as_bytes().to_vec()).ok_or(Error::NoData)
    }

    pub fn restore_session(&mut self, saved: &[u8]) -> Result<String, Error> {
        let saved = std::str::from_utf8(saved).map_err(|_| Error::InvalidInput)?;
        let name = self.runtime.block_on(self.account.restore_session(saved))?;
        self.publish_discovery_session();
        Ok(name)
    }

    fn restore_login(&mut self) -> Result<String, Error> {
        let result = self.runtime.block_on(self.account.restore_login());
        self.publish_discovery_session();
        result
    }
    pub fn account_face(&self) -> String { self.account.account_face() }
    pub fn cancel_login(&mut self, attempt: u64) { self.account.cancel_login(attempt); }
    pub fn sign_out(&mut self) -> Result<(), Error> {
        let result = self.account.sign_out();
        self.publish_discovery_session();
        result
    }
    pub fn comments(&mut self, bvid: &str, page: u32, root: u64) -> Result<ffi::CommentPage, Error> {
        self.runtime.block_on(self.account.comments(bvid, page, root))
    }

    pub fn discover(&self, seed: &str) -> Result<Vec<ffi::SearchItem>, Error> {
        let cookie = self.discovery_session.0.lock().ok().and_then(|value| value.clone());
        self.runtime
            .block_on(discovery::fetch(&self.client, cookie.as_ref(), seed))
            .map(video_rows)
    }
    pub fn discover_artists(&self, seed: &str) -> Result<Vec<ffi::Artist>, Error> {
        // The isolated artist worker uses public recommendations, never account credentials.
        self.runtime.block_on(discovery::discover_artists(&self.client, None, seed))
            .map(|rows| {
                rows.into_iter()
                    .map(|artist| ffi::Artist { name: artist.name, tag: artist.tag })
                    .collect()
            })
    }
    pub fn dash_preview(&self, bvid: &str, cid: u64) -> Result<Vec<String>, Error> {
        if !input::is_bvid(bvid) || cid == 0 { return Err(Error::InvalidInput); }
        let data = self.runtime.block_on(self.account.api("/x/player/playurl", &[
            ("bvid", bvid), ("cid", &cid.to_string()), ("fnval", "16"), ("qn", "32"),
        ]))?;
        Ok(source::select_dash_video(&data)?.into_iter().map(Into::into).collect())
    }

    pub fn preview_source(&self, bvid: &str, cid: u64) -> Result<String, Error> {
        if !input::is_bvid(bvid) || cid == 0 { return Err(Error::InvalidInput); }
        let data = self.runtime.block_on(self.account.api("/x/player/playurl", &[
            ("bvid", bvid), ("cid", &cid.to_string()), ("fnval", "1"), ("platform", "html5"),
            ("high_quality", "1"), ("qn", "64"),
        ]))?;
        Ok(source::select_video(&data)?.into())
    }
}

pub use ffi::{HomeBatch, HomeCandidate, UpdateInfo};
use update::{check_update, download_update};
use home::home_batch;

fn starter_picks() -> Vec<ffi::SearchItem> {
    video_rows(discovery::starter_picks())
}

fn starter_artists() -> Vec<ffi::Artist> {
    discovery::starter_artists()
        .into_iter()
        .map(|artist| ffi::Artist { name: artist.name, tag: artist.tag })
        .collect()
}

fn video_rows(items: Vec<search::Item>) -> Vec<ffi::SearchItem> {
    items.into_iter().map(|row| ffi::SearchItem {
        bvid: row.bvid, title: row.title, author: row.author,
        cover: row.cover, duration: row.duration,
    }).collect()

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
        self.inner.add_favorite(&Track {
            bvid: track.bvid.clone(),
            cid: track.cid,
            title: track.title.clone(),
            video_title: None,
            artist: track.artist.clone(),
            cover: track.cover.clone(),
        })
    }
    fn remove_favorite(&self, bvid: &str, cid: u64) -> Result<(), Error> { self.inner.remove_favorite(bvid, cid) }
    fn favorites(&self) -> Result<Vec<ffi::Track>, Error> {
        Ok(self.inner.favorites()?.iter().map(to_ffi_track).collect())
    }
    fn is_favorite(&self, bvid: &str, cid: u64) -> Result<bool, Error> { self.inner.is_favorite(bvid, cid) }
    fn play_favorite(&mut self, bvid: &str, cid: u64) -> Result<ffi::FavoritePlayback, Error> {
        let (snapshot, playback) = self.inner.play_favorite(bvid, cid)?;
        Ok(ffi::FavoritePlayback { snapshot: to_ffi_snapshot(&snapshot), playback: to_ffi_playback(&playback) })
    }
    fn play_all_favorites(&mut self) -> Result<ffi::FavoritePlayback, Error> {
        let (snapshot, playback) = self.inner.play_all_favorites()?;
        Ok(ffi::FavoritePlayback { snapshot: to_ffi_snapshot(&snapshot), playback: to_ffi_playback(&playback) })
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
}
