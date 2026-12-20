//! UniFFI 绑定层：只做类型转换和并发包装，不放业务规则（业务规则在 musea_core）。
//!
//! 三个约束决定了这里的形状：
//!   - core 的 `Engine` 方法全是 `&mut self` 且同步阻塞（内含网络），
//!     而 UniFFI 对象必须 `Send + Sync`、方法只能是 `&self` → 用 `Mutex` 包住。
//!   - 宿主（Kotlin）不能被阻塞 → 调用方必须放到后台线程，并保持单一写入口，
//!     等价于桌面端那个独占 `Library`（这里叫 PlayerLibrary）的播放 Worker 线程。
//!   - UniFFI 把 `u64`/`u32` 映射成 Kotlin 的 `ULong`/`UInt`，不好用；
//!     这里统一对外用 `i64`/`i32`（会话号、cid、entry_id 都远小于 i64 上限）。

use std::sync::{Arc, Mutex, MutexGuard};
use musea_core::engine::{Engine, PlaybackView};
use musea_core::error::Error;
use musea_core::discovery;
use musea_core::search;
use musea_core::session::{PlayOrder as CorePlayOrder, PlayState as CorePlayState, QueueItem as CoreQueueItem, Track as CoreTrack};
use uniffi::{Enum, Object, Record};

uniffi::setup_scaffolding!();

// ---------- 数据类型 ----------

#[derive(Record)]
pub struct Track {
    pub bvid: String,
    pub cid: i64,
    /// 展示用标题；多分 P 时是「视频标题 · 分 P 名」。
    pub title: String,
    /// 视频本身的标题；从本地数据恢复的旧条目可能没有。
    pub video_title: Option<String>,
    pub artist: String,
    pub cover: String,
}

impl From<CoreTrack> for Track {
    fn from(value: CoreTrack) -> Self {
        Self { bvid: value.bvid, cid: value.cid as i64, title: value.title, video_title: value.video_title, artist: value.artist, cover: value.cover }
    }
}

impl From<Track> for CoreTrack {
    fn from(value: Track) -> Self {
        Self { bvid: value.bvid, cid: value.cid as u64, title: value.title, video_title: value.video_title, artist: value.artist, cover: value.cover }
    }
}

#[derive(Record)]
pub struct QueueItem {
    pub entry_id: i64,
    pub track: Track,
}

impl From<CoreQueueItem> for QueueItem {
    fn from(value: CoreQueueItem) -> Self {
        Self { entry_id: value.entry_id as i64, track: value.track.into() }
    }
}

/// 当前播放状态。playing/paused 由宿主播放器回报；loading 表示已切歌、等待宿主就绪。
#[derive(Enum)]
pub enum PlayState {
    Idle,
    Loading,
    Playing,
    Paused,
    Failed,
}

impl From<CorePlayState> for PlayState {
    fn from(value: CorePlayState) -> Self {
        match value {
            CorePlayState::Idle => Self::Idle,
            CorePlayState::Loading => Self::Loading,
            CorePlayState::Playing => Self::Playing,
            CorePlayState::Paused => Self::Paused,
            CorePlayState::Failed => Self::Failed,
        }
    }
}

#[derive(Record)]
pub struct Playback {
    pub state: PlayState,
    /// 一次切歌一个会话号；宿主回报播放事件时必须原样带回。
    pub session: i64,
    pub entry_id: Option<i64>,
    pub track: Option<Track>,
    /// 回环代理地址，仅在 loading 时非空。
    pub source: String,
    /// failed 时给用户看的原因。
    pub message: String,
    pub resume_ms: i64,
    pub first_cid: i64,
    /// 为 true 时宿主需要重新拉取队列（queueSnapshot）。
    pub queue_changed: bool,
    pub has_next: bool,
    pub has_previous: bool,
}

impl From<PlaybackView> for Playback {
    fn from(value: PlaybackView) -> Self {
        Self {
            state: value.state.into(),
            session: value.session as i64,
            entry_id: value.entry_id.map(|id| id as i64),
            track: value.track.map(Into::into),
            source: value.source,
            message: value.message,
            resume_ms: value.resume_ms as i64,
            first_cid: value.first_cid as i64,
            queue_changed: value.queue_changed,
            has_next: value.has_next,
            has_previous: value.has_previous,
        }
    }
}

#[derive(Record)]
pub struct QueueSnapshot {
    pub queue: Vec<QueueItem>,
    pub duplicate_count: i64,
    /// 为 true 时宿主必须停止播放器。
    pub stop: bool,
    pub clear_current: bool,
    pub has_next: bool,
    pub has_previous: bool,
}

impl From<musea_core::engine::QueueSnapshot> for QueueSnapshot {
    fn from(value: musea_core::engine::QueueSnapshot) -> Self {
        Self {
            queue: value.queue.into_iter().map(Into::into).collect(),
            duplicate_count: value.duplicate_count as i64,
            stop: value.stop,
            clear_current: value.clear_current,
            has_next: value.has_next,
            has_previous: value.has_previous,
        }
    }
}

#[derive(Record)]
pub struct VideoQueue {
    pub snapshot: QueueSnapshot,
    pub first_entry_id: i64,
}

#[derive(Record)]
pub struct SearchItem {
    pub bvid: String,
    pub title: String,
    pub author: String,
    pub cover: String,
    /// B 站给出的格式化时长（如 "2:42:02"），不是秒数。
    pub duration: String,
}

impl From<search::Item> for SearchItem {
    fn from(value: search::Item) -> Self {
        Self { bvid: value.bvid, title: value.title, author: value.author, cover: value.cover, duration: value.duration }
    }
}

#[derive(Record)]
pub struct SearchPage {
    pub items: Vec<SearchItem>,
    pub has_more: bool,
}

#[derive(Record)]
pub struct Artist {
    pub name: String,
    /// 一句标签，如「华语流行」「UP 主」。
    pub tag: String,
}

#[derive(Record)]
pub struct VideoPart {
    pub cid: i64,
    pub name: String,
    /// 秒数；未知时为 0。
    pub duration_secs: i32,
}

/// 一个视频的全部分 P。
#[derive(Record)]
pub struct VideoParts {
    pub title: String,
    pub artist: String,
    pub cover: String,
    pub parts: Vec<VideoPart>,
}

#[derive(Record)]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub count: i64,
}

#[derive(Record)]
pub struct QueuePlayback {
    pub snapshot: QueueSnapshot,
    pub playback: Playback,
}

#[derive(Enum)]
pub enum PlayOrder {
    Sequential,
    RepeatAll,
    RepeatOne,
    Shuffle,
}

// ---------- 错误 ----------

/// 抛给 Kotlin 的异常，变体与 core 的 `Error` 一一对应。
///
/// `detail` 是可直接展示的中文提示（来自 core 的 user_message）。字段不能叫 `message`：
/// 生成的 Kotlin 异常类继承自 Throwable，同名属性会产生歧义而编译不过。
/// Kotlin 侧的类名是 `MuseaException`（UniFFI 会去掉 Error 后缀再加 Exception）。
#[derive(Debug, uniffi::Error)]
pub enum MuseaError {
    InvalidInput { detail: String },
    /// `code` 是 B 站接口返回的错误码。
    Platform { code: i32, detail: String },
    NoData { detail: String },
    NoAudio { detail: String },
    NoVideo { detail: String },
    NoPart { detail: String },
    Network { detail: String },
    Storage { detail: String },
    Internal { detail: String },
}

impl From<Error> for MuseaError {
    fn from(value: Error) -> Self {
        let detail = value.user_message();
        match value {
            Error::InvalidInput => Self::InvalidInput { detail },
            Error::Platform(code, _) => Self::Platform { code, detail },
            Error::NoData => Self::NoData { detail },
            Error::NoAudio => Self::NoAudio { detail },
            Error::NoVideo => Self::NoVideo { detail },
            Error::NoPart => Self::NoPart { detail },
            Error::Network(_) => Self::Network { detail },
            Error::Storage(_) => Self::Storage { detail },
            Error::Internal(_) => Self::Internal { detail },
        }
    }
}

impl std::fmt::Display for MuseaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let detail = match self {
            Self::InvalidInput { detail }
            | Self::Platform { detail, .. }
            | Self::NoData { detail }
            | Self::NoAudio { detail }
            | Self::NoVideo { detail }
            | Self::NoPart { detail }
            | Self::Network { detail }
            | Self::Storage { detail }
            | Self::Internal { detail } => detail,
        };
        write!(f, "{detail}")
    }
}

fn poisoned() -> MuseaError {
    MuseaError::Internal { detail: "内部错误：播放状态的锁已被破坏".into() }
}

// ---------- 播放库 ----------

/// 播放、队列、收藏。所有方法同步阻塞，宿主必须从后台线程调用。
///
/// 对应桌面端的 `Library`；这里不叫 Library，是因为生成的 Kotlin 里会和 JNA 的
/// `com.sun.jna.Library` 接口同名冲突。
#[derive(Object)]
pub struct PlayerLibrary {
    engine: Mutex<Engine>,
}

#[uniffi::export]
impl PlayerLibrary {
    /// 打开（或新建）`data_dir/musea.db`，并恢复上次的队列与设置。
    #[uniffi::constructor]
    pub fn new(data_dir: String) -> Result<Arc<Self>, MuseaError> {
        let engine = Engine::new(&data_dir)?;
        Ok(Arc::new(Self { engine: Mutex::new(engine) }))
    }

    /// 解析输入（BV 号或视频链接）并入队，返回入队后的队列快照和首个条目。
    #[uniffi::method]
    pub fn enqueue_video(&self, input: String) -> Result<VideoQueue, MuseaError> {
        let (snapshot, first_entry_id) = self.lock()?.enqueue_video(&input)?;
        Ok(VideoQueue { snapshot: snapshot.into(), first_entry_id: first_entry_id as i64 })
    }

    #[uniffi::method]
    pub fn play_video(&self, input: String) -> Result<QueuePlayback, MuseaError> {
        let (snapshot, playback) = self.lock()?.play_video(&input)?;
        Ok(QueuePlayback { snapshot: snapshot.into(), playback: playback.into() })
    }

    pub fn play(&self, entry_id: i64) -> Result<Playback, MuseaError> {
        Ok(self.lock()?.play(entry_id as u64)?.into())
    }

    #[uniffi::method]
    pub fn next(&self) -> Result<Playback, MuseaError> {
        Ok(self.lock()?.next()?.into())
    }

    #[uniffi::method]
    pub fn previous(&self) -> Result<Playback, MuseaError> {
        Ok(self.lock()?.previous()?.into())
    }

    #[uniffi::method]
    pub fn retry(&self) -> Result<Playback, MuseaError> {
        Ok(self.lock()?.retry()?.into())
    }

    #[uniffi::method]
    pub fn report_ready(&self, session: i64) -> Result<Playback, MuseaError> {
        Ok(self.lock()?.ready(session as u64)?.into())
    }

    #[uniffi::method]
    pub fn report_failed(&self, session: i64, reason: String) -> Result<Playback, MuseaError> {
        Ok(self.lock()?.failed(session as u64, &reason)?.into())
    }

    #[uniffi::method]
    pub fn report_pause(&self, session: i64, paused: bool) -> Result<Playback, MuseaError> {
        Ok(self.lock()?.pause(session as u64, paused)?.into())
    }

    /// 宿主播放到结尾时回报；Rust 决定是切下一首（返回新的 loading 会话）还是停止。
    #[uniffi::method]
    pub fn report_ended(&self, session: i64) -> Result<Playback, MuseaError> {
        Ok(self.lock()?.ended(session as u64)?.into())
    }

    #[uniffi::method]
    pub fn playback(&self) -> Result<Playback, MuseaError> {
        Ok(self.lock()?.playback()?.into())
    }

    #[uniffi::method]
    pub fn publish_preview(&self, bvid: String, cid: i64, source: String) -> Result<String, MuseaError> {
        Ok(self.lock()?.publish_preview(&bvid, cid as u64, &source)?)
    }

    pub fn clear_preview(&self) -> Result<(), MuseaError> {
        self.lock()?.clear_preview();
        Ok(())
    }

    pub fn queue_snapshot(&self) -> Result<QueueSnapshot, MuseaError> {
        Ok(self.lock()?.queue_snapshot()?.into())
    }

    #[uniffi::method]
    pub fn queue(&self) -> Result<Vec<QueueItem>, MuseaError> {
        Ok(self.lock()?.queue()?.into_iter().map(Into::into).collect())
    }

    #[uniffi::method]
    pub fn remove(&self, entry_id: i64) -> Result<QueueSnapshot, MuseaError> {
        Ok(self.lock()?.remove(entry_id as u64)?.into())
    }

    #[uniffi::method]
    pub fn has_next(&self) -> Result<bool, MuseaError> {
        Ok(self.lock()?.has_next()?)
    }

    #[uniffi::method]
    pub fn has_previous(&self) -> Result<bool, MuseaError> {
        Ok(self.lock()?.has_previous()?)
    }

    #[uniffi::method]
    pub fn set_progress(&self, session: i64, ms: i64) -> Result<(), MuseaError> {
        self.lock()?.set_progress(session as u64, ms as u64)?;
        Ok(())
    }

    #[uniffi::method]
    pub fn set_volume(&self, volume: f32) -> Result<(), MuseaError> {
        self.lock()?.set_volume(volume)?;
        Ok(())
    }

    #[uniffi::method]
    pub fn restored_volume(&self) -> Result<f32, MuseaError> {
        Ok(self.lock()?.restored_volume()?)
    }

    #[uniffi::method]
    pub fn play_order(&self) -> Result<PlayOrder, MuseaError> {
        Ok(match self.lock()?.play_order() {
            CorePlayOrder::Sequential => PlayOrder::Sequential,
            CorePlayOrder::RepeatAll => PlayOrder::RepeatAll,
            CorePlayOrder::RepeatOne => PlayOrder::RepeatOne,
            CorePlayOrder::Shuffle => PlayOrder::Shuffle,
        })
    }

    #[uniffi::method]
    pub fn set_play_order(&self, order: PlayOrder) -> Result<(), MuseaError> {
        let order = match order {
            PlayOrder::Sequential => CorePlayOrder::Sequential,
            PlayOrder::RepeatAll => CorePlayOrder::RepeatAll,
            PlayOrder::RepeatOne => CorePlayOrder::RepeatOne,
            PlayOrder::Shuffle => CorePlayOrder::Shuffle,
        };
        self.lock()?.set_play_order(order)?;
        Ok(())
    }

    #[uniffi::method]
    pub fn favorites(&self) -> Result<Vec<Track>, MuseaError> {
        Ok(self.lock()?.favorites()?.into_iter().map(Into::into).collect())
    }

    #[uniffi::method]
    pub fn add_favorite(&self, track: Track) -> Result<(), MuseaError> {
        self.lock()?.add_favorite(&track.into())?;
        Ok(())
    }

    #[uniffi::method]
    pub fn remove_favorite(&self, bvid: String, cid: i64) -> Result<(), MuseaError> {
        self.lock()?.remove_favorite(&bvid, cid as u64)?;
        Ok(())
    }

    #[uniffi::method]
    pub fn is_favorite(&self, bvid: String, cid: i64) -> Result<bool, MuseaError> {
        Ok(self.lock()?.is_favorite(&bvid, cid as u64)?)
    }

    /// 播放收藏里的某一首：整个收藏列表入队，从这首开始。
    #[uniffi::method]
    pub fn play_favorite(&self, bvid: String, cid: i64) -> Result<QueuePlayback, MuseaError> {
        let (snapshot, playback) = self.lock()?.play_favorite(&bvid, cid as u64)?;
        Ok(QueuePlayback { snapshot: snapshot.into(), playback: playback.into() })
    }

    #[uniffi::method]
    pub fn play_all_favorites(&self) -> Result<QueuePlayback, MuseaError> {
        let (snapshot, playback) = self.lock()?.play_all_favorites()?;
        Ok(QueuePlayback { snapshot: snapshot.into(), playback: playback.into() })
    }

    /// 把输入（BV 号或带 ?p=N 的链接）对应的**单个**分 P 加入队列末尾，不改变当前播放。
    #[uniffi::method]
    pub fn open(&self, input: String) -> Result<QueueSnapshot, MuseaError> {
        Ok(self.lock()?.open(&input)?.into())
    }

    /// 查询一个视频的信息和全部分 P。会访问网络。
    #[uniffi::method]
    pub fn video_parts(&self, input: String) -> Result<VideoParts, MuseaError> {
        let (meta, parts) = self.lock()?.video_parts(&input)?;
        Ok(VideoParts {
            title: meta.title,
            artist: meta.artist,
            cover: meta.cover,
            parts: parts
                .into_iter()
                .map(|part| VideoPart { cid: part.cid as i64, name: part.name, duration_secs: part.duration_secs as i32 })
                .collect(),
        })
    }

    #[uniffi::method]
    pub fn remove_duplicates(&self) -> Result<QueueSnapshot, MuseaError> {
        Ok(self.lock()?.remove_duplicates()?.into())
    }

    /// 把当前队列存成歌单，返回歌单 id。
    #[uniffi::method]
    pub fn save_playlist(&self, name: String) -> Result<i64, MuseaError> {
        Ok(self.lock()?.save_playlist(&name)?)
    }

    #[uniffi::method]
    pub fn playlists(&self) -> Result<Vec<Playlist>, MuseaError> {
        Ok(self.lock()?.playlists()?.into_iter().map(|list| Playlist { id: list.id, name: list.name, count: list.count as i64 }).collect())
    }

    /// 把歌单加入队列末尾。
    #[uniffi::method]
    pub fn load_playlist(&self, id: i64) -> Result<QueueSnapshot, MuseaError> {
        Ok(self.lock()?.load_playlist(id)?.into())
    }

    #[uniffi::method]
    pub fn delete_playlist(&self, id: i64) -> Result<(), MuseaError> {
        self.lock()?.delete_playlist(id)?;
        Ok(())
    }
}

#[derive(Record)]
pub struct HomeCandidate {
    pub id: String,
    pub title: String,
    pub bundled: bool,
    pub personal: bool,
}

#[derive(Record)]
pub struct HomeBatch {
    pub ids: Vec<String>,
    pub recent: Vec<String>,
    pub heroes: Vec<String>,
}

#[uniffi::export]
pub fn home_batch(rows: Vec<HomeCandidate>, recent: Vec<String>, heroes: Vec<String>, current: Vec<String>) -> HomeBatch {
    let rows = rows.into_iter().map(|r| musea_core::HomeCandidate {
        id: r.id, title: r.title, bundled: r.bundled, personal: r.personal,
    }).collect();
    let batch = musea_core::home::home_batch(rows, recent, heroes, current);
    HomeBatch { ids: batch.ids, recent: batch.recent, heroes: batch.heroes }
}

/// 内置的起始推荐，不访问网络。
#[uniffi::export]
pub fn starter_picks() -> Vec<SearchItem> {
    discovery::starter_picks().into_iter().map(Into::into).collect()
}

/// 内置的起始艺人，不访问网络。
#[uniffi::export]
pub fn starter_artists() -> Vec<Artist> {
    discovery::starter_artists().into_iter().map(|artist| Artist { name: artist.name, tag: artist.tag }).collect()
}

impl PlayerLibrary {
    fn lock(&self) -> Result<MutexGuard<'_, Engine>, MuseaError> {
        self.engine.lock().map_err(|_| poisoned())
    }
}

// ---------- 搜索 ----------

#[derive(Record)]
pub struct Caption {
    pub ms: i64,
    pub end_ms: i64,
    pub text: String,
}
#[derive(Record)]
pub struct Captions {
    pub language: String,
    pub needs_login: bool,
    pub lines: Vec<Caption>,
}
#[derive(Record)]
pub struct Reply {
    pub id: String,
    pub author: String,
    pub text: String,
    pub replies: i64,
    pub likes: i64,
    pub avatar: String,
    pub by_uploader: bool,
}
#[derive(Record)]
pub struct Replies {
    pub items: Vec<Reply>,
    pub next: i32,
    pub total: i64,
}
#[derive(Record)]
pub struct LoginCode {
    pub size: i32,
    pub cells: Vec<u8>,
}

#[derive(Object)]
pub struct VideoSearch {
    worker: Mutex<Box<musea_core::VideoSearch>>,
}
impl VideoSearch {
    fn lock(&self) -> Result<MutexGuard<'_, Box<musea_core::VideoSearch>>, MuseaError> {
        self.worker.lock().map_err(|_| poisoned())
    }
}
#[uniffi::export]
impl VideoSearch {
    #[uniffi::constructor]
    pub fn new() -> Result<Arc<Self>, MuseaError> {
        Ok(Arc::new(Self { worker: Mutex::new(musea_core::new_video_search()?) }))
    }

    pub fn search_videos(&self, keyword: String, page: i32) -> Result<SearchPage, MuseaError> {
        let page = self.lock()?.search_videos(&keyword, page as u32)?;
        Ok(SearchPage { items: page.items.into_iter().map(|v| SearchItem {
            bvid:v.bvid, title:v.title, author:v.author, cover:v.cover, duration:v.duration
        }).collect(), has_more: page.has_more })
    }

    pub fn discover(&self, seed: String) -> Result<Vec<SearchItem>, MuseaError> {
        Ok(self.lock()?.discover(&seed)?.into_iter().map(|v| SearchItem {
            bvid:v.bvid, title:v.title, author:v.author, cover:v.cover, duration:v.duration
        }).collect())
    }

    pub fn discover_artists(&self, seed: String) -> Result<Vec<Artist>, MuseaError> {
        Ok(self.lock()?.discover_artists(&seed)?.into_iter()
            .map(|v| Artist { name:v.name, tag:v.tag }).collect())
    }

    pub fn captions(&self, bvid: String, cid: i64) -> Result<Captions, MuseaError> {
        let data = self.lock()?.subtitles(&bvid, cid as u64)?;
        Ok(Captions { language: data.language, needs_login:data.needs_login, lines:data.lines.into_iter()
            .map(|v| Caption { ms:v.ms as i64, end_ms:v.end_ms as i64, text:v.text }).collect() })
    }

    pub fn comments(&self, bvid: String, page: i32, root: i64) -> Result<Replies, MuseaError> {
        let data = self.lock()?.comments(&bvid, page as u32, root as u64)?;
        Ok(Replies { next:data.next as i32, total:data.total as i64, items:data.items.into_iter()
            .map(|v| Reply { id:v.id, author:v.author, text:v.text, avatar:v.avatar,
                by_uploader:v.by_uploader, replies:v.replies as i64, likes:v.likes as i64 }).collect() })
    }

    pub fn login_code(&self, attempt: i64) -> Result<LoginCode, MuseaError> {
        let qr = self.lock()?.generate_login(attempt as u64)?;
        Ok(LoginCode { size:qr.size as i32, cells:qr.cells })
    }

    pub fn poll_login(&self, attempt: i64) -> Result<String, MuseaError> {
        Ok(self.lock()?.poll_login(attempt as u64)?)
    }

    pub fn commit_login(&self, attempt: i64) -> Result<String, MuseaError> {
        Ok(self.lock()?.commit_login(attempt as u64)?.name)
    }

    pub fn account_face(&self) -> Result<String, MuseaError> {
        Ok(self.lock()?.account_face())
    }

    pub fn session_bytes(&self) -> Result<Vec<u8>, MuseaError> {
        Ok(self.lock()?.session_bytes()?)
    }

    pub fn restore_session(&self, saved: Vec<u8>) -> Result<String, MuseaError> {
        Ok(self.lock()?.restore_session(&saved)?)
    }

    pub fn cancel_login(&self, attempt: i64) -> Result<(), MuseaError> {
        self.lock()?.cancel_login(attempt as u64);
        Ok(())
    }

    pub fn sign_out(&self) -> Result<(), MuseaError> {
        Ok(self.lock()?.sign_out()?)
    }

    pub fn dash_preview(&self, bvid: String, cid: i64) -> Result<Vec<String>, MuseaError> {
        Ok(self.lock()?.dash_preview(&bvid, cid as u64)?)
    }

    pub fn preview_source(&self, bvid: String, cid: i64) -> Result<String, MuseaError> {
        Ok(self.lock()?.preview_source(&bvid, cid as u64)?)
    }
}

#[derive(Record)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: String,
    pub name: String,
    pub size: u64,
    pub digest: String,
}

#[uniffi::export]
pub fn check_update(current: String) -> Result<UpdateInfo, MuseaError> {
    let info = musea_core::update::check_update(&current, "android.apk", "")
        .map_err(|detail| MuseaError::Network { detail })?;
    Ok(UpdateInfo {
        version: info.version, notes: info.notes, name: info.name,
        size: info.size, digest: info.digest,
    })
}

#[uniffi::export]
pub fn download_update(info: UpdateInfo, path: String) -> Result<(), MuseaError> {
    let info = musea_core::UpdateInfo {
        version: info.version, notes: info.notes, name: info.name,
        size: info.size, digest: info.digest,
    };
    musea_core::update::download_update(&info, &path, "")
        .map_err(|detail| MuseaError::Network { detail })
}
