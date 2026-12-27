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
#[cfg(target_os = "android")]
#[jni::jni_mangle("app.musea.player.MuseaApp")]
pub fn initVerifier<'local>(
    mut env: jni::EnvUnowned<'local>,
    _app: jni::objects::JObject<'local>,
    context: jni::objects::JObject<'local>,
) {
    env.with_env(|env| rustls_platform_verifier::android::init_with_env(env, context))
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>();
}

use musea_core::engine::{Engine, PlaybackView};
use musea_core::error::Error;
use musea_core::discovery;
use musea_core::provider::bilibili;
use musea_core::session::{PlayOrder as CorePlayOrder, PlayState as CorePlayState, QueueItem as CoreQueueItem, Track as CoreTrack, TrackKey as CoreTrackKey};
use uniffi::{Enum, Object, Record};

uniffi::setup_scaffolding!();

// ---------- 数据类型 ----------

/// 统一歌曲模型：来源插件 + 平台资源 ID（`provider:source_id`）。
#[derive(Record)]
pub struct Track {
    /// 来源插件 ID：`bilibili` / `qqmusic` / `netease`。
    pub provider: String,
    /// 平台内资源 ID；B 站为 `BV 号:CID`，`CID` 为 0 表示历史上未指定分 P。
    pub source_id: String,
    /// 展示用标题；B 站多分 P 时是「视频标题 · 分 P 名」。
    pub title: String,
    pub artist: String,
    pub cover: String,
    /// 所属合集：音乐平台为专辑，B 站多分 P 视频为视频标题。
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
}

impl From<CoreTrack> for Track {
    fn from(value: CoreTrack) -> Self {
        Self {
            provider: value.key.provider, source_id: value.key.source_id, title: value.title,
            artist: value.artist, cover: value.cover, album: value.album, duration_ms: value.duration_ms,
        }
    }
}

impl From<Track> for CoreTrack {
    fn from(value: Track) -> Self {
        Self {
            key: CoreTrackKey { provider: value.provider, source_id: value.source_id },
            title: value.title, artist: value.artist, cover: value.cover, album: value.album, duration_ms: value.duration_ms,
        }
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
    /// 来源插件 ID。
    pub provider: String,
    /// 资源类型编码（0 单曲 / 4 视频）。
    pub kind: u8,
    /// 平台内资源 ID；B 站视频即 BV 号。
    pub id: String,
    /// 可收藏的资源键（`provider:source_id`）；不可收藏时为空。
    pub key: String,
    pub title: String,
    pub author: String,
    pub cover: String,
    /// 平台给出的格式化时长（如 "2:42:02"），不是秒数。
    pub duration: String,
    pub rank: u32,
}

impl From<musea_core::SearchItem> for SearchItem {
    fn from(value: musea_core::SearchItem) -> Self {
        Self { provider: value.provider, kind: value.kind, id: value.id, key: value.key, title: value.title, author: value.author, cover: value.cover, duration: value.duration, rank: value.rank }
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

/// 设置页「账号」分类的一行。
#[derive(Record)]
pub struct AccountRow {
    pub provider: String,
    pub name: String,
    pub avatar: String,
    /// 用户可见的状态文案（未登录 / 登录中 / 已过期）；已登录为空。
    pub state: String,
    pub membership: String,
    pub preferred: bool,
}

impl From<musea_core::AccountRow> for AccountRow {
    fn from(value: musea_core::AccountRow) -> Self {
        Self { provider: value.provider, name: value.name, avatar: value.avatar, state: value.state, membership: value.membership, preferred: value.preferred }
    }
}

/// 音源插件状态。
#[derive(Record)]
pub struct ProviderStatus {
    pub id: String,
    pub name: String,
    pub description: String,
    pub enabled: bool,
    /// 0 未登录 / 1 登录中 / 2 已登录 / 3 已过期。
    pub account: u8,
    pub signed_in: bool,
    pub active: bool,
    pub notice: String,
    pub capabilities: Vec<u8>,
}

impl From<musea_core::ProviderStatus> for ProviderStatus {
    fn from(value: musea_core::ProviderStatus) -> Self {
        Self {
            id: value.id, name: value.name, description: value.description, enabled: value.enabled,
            account: value.account, signed_in: value.signed_in, active: value.active, notice: value.notice, capabilities: value.capabilities,
        }
    }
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

#[uniffi::export]
pub fn select_feed(request:String)->String {
    musea_core::home::select_feed(&request)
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
    /// 音源插件已关闭。`name` 是插件展示名。
    ProviderDisabled { name: String, detail: String },
    /// 需要登录对应平台。
    LoginRequired { name: String, detail: String },
    /// 登录已过期。
    LoginExpired { name: String, detail: String },
    /// 当前资源没有播放权限。
    PermissionDenied { detail: String },
    /// 当前资源仅支持试听。
    PreviewOnly { detail: String },
    /// 当前客户端或平台授权不支持。
    Unsupported { detail: String },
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
            Error::ProviderDisabled(name) => Self::ProviderDisabled { name, detail },
            Error::LoginRequired(name) => Self::LoginRequired { name, detail },
            Error::LoginExpired(name) => Self::LoginExpired { name, detail },
            Error::PermissionDenied => Self::PermissionDenied { detail },
            Error::PreviewOnly => Self::PreviewOnly { detail },
            Error::Unsupported(_) => Self::Unsupported { detail },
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
            | Self::ProviderDisabled { detail, .. }
            | Self::LoginRequired { detail, .. }
            | Self::LoginExpired { detail, .. }
            | Self::PermissionDenied { detail }
            | Self::PreviewOnly { detail }
            | Self::Unsupported { detail }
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

fn track_key(key: &str) -> Result<CoreTrackKey, MuseaError> {
    CoreTrackKey::parse(key).ok_or_else(|| MuseaError::Internal { detail: format!("无效的资源键：{key}") })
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
    pub fn enqueue_catalog(&self, track: Track) -> Result<QueueSnapshot, MuseaError> {
        Ok(self.lock()?.enqueue_catalog(track.into())?.into())
    }

    pub fn play_favorites_from(&self, provider: String) -> Result<QueuePlayback, MuseaError> {
        let (snapshot, playback) = self.lock()?.play_favorites_from(&provider)?;
        Ok(QueuePlayback { snapshot: snapshot.into(), playback: playback.into() })
    }

    pub fn play_tracks(&self, tracks: Vec<Track>) -> Result<QueuePlayback, MuseaError> {
        let (snapshot, playback) = self.lock()?.play_songs(tracks.into_iter().map(Into::into).collect())?;
        Ok(QueuePlayback { snapshot: snapshot.into(), playback: playback.into() })
    }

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
    pub fn remove_favorite(&self, key: String) -> Result<(), MuseaError> {
        self.lock()?.remove_favorite(&track_key(&key)?)?;
        Ok(())
    }

    #[uniffi::method]
    pub fn is_favorite(&self, key: String) -> Result<bool, MuseaError> {
        Ok(self.lock()?.is_favorite(&track_key(&key)?)?)
    }

    /// 播放收藏里的某一首：整个收藏列表入队，从这首开始。
    #[uniffi::method]
    pub fn play_favorite(&self, key: String) -> Result<QueuePlayback, MuseaError> {
        let (snapshot, playback) = self.lock()?.play_favorite(&track_key(&key)?)?;
        Ok(QueuePlayback { snapshot: snapshot.into(), playback: playback.into() })
    }

    /// 最近播放，最近的在前。
    #[uniffi::method]
    pub fn recent(&self) -> Result<Vec<Track>, MuseaError> {
        Ok(self.lock()?.recent(musea_core::store::RECENT_LIMIT)?.into_iter().map(Into::into).collect())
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

    #[uniffi::method]
    pub fn playable_only(&self) -> Result<bool, MuseaError> {
        Ok(self.lock()?.playable_only())
    }

    #[uniffi::method]
    pub fn set_playable_only(&self, enabled: bool) -> Result<(), MuseaError> {
        Ok(self.lock()?.set_playable_only(enabled)?)
    }

    #[uniffi::method]
    pub fn curated_mode(&self) -> Result<String, MuseaError> {
        Ok(self.lock()?.curated_mode()?)
    }

    #[uniffi::method]
    pub fn set_curated_mode(&self, mode: String) -> Result<(), MuseaError> {
        Ok(self.lock()?.set_curated_mode(&mode)?)
    }

    #[uniffi::method]
    pub fn sync_sources(&self) -> Result<(), MuseaError> {
        self.lock()?.sync_sources();
        Ok(())
    }

    #[uniffi::method]
    pub fn play_recent(&self, key: String) -> Result<QueuePlayback, MuseaError> {
        let key = track_key(&key)?;
        let (snapshot, playback) = self.lock()?.play_recent(&key)?;
        Ok(QueuePlayback { snapshot: snapshot.into(), playback: playback.into() })
    }

    #[uniffi::method]
    pub fn preferred_provider(&self) -> Result<String, MuseaError> {
        Ok(self.lock()?.preferred_name_provider()?)
    }

    pub fn set_preferred_provider(&self, id: String) -> Result<(), MuseaError> {
        Ok(self.lock()?.set_preferred_name_provider(&id)?)
    }

    pub fn providers(&self) -> Result<Vec<ProviderStatus>, MuseaError> {
        Ok(self.lock()?.providers().into_iter().map(musea_core::to_ffi_status).map(ProviderStatus::from).collect())
    }

    /// 启用或关闭音源插件。关闭只隐藏来源，不删除任何本地数据。
    #[uniffi::method]
    pub fn set_provider_enabled(&self, id: String, enabled: bool) -> Result<(), MuseaError> {
        self.lock()?.set_provider_enabled(&id, enabled)?;
        Ok(())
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

/// 从统一歌曲模型取 B 站视频的 BV 号；不是 B 站视频时为 None。
/// 选集、分享链接等仍是 B 站专属功能，宿主用它驱动这些入口。
#[uniffi::export]
pub fn track_bvid(track: Track) -> Option<String> {
    (track.provider == musea_core::provider::ids::BILIBILI)
        .then(|| bilibili::parse_episode_id(&track.source_id).map(|(bvid, _)| bvid.to_owned())).flatten()
}

/// B 站视频的分 P CID；不是 B 站视频时为 0。
#[uniffi::export]
pub fn track_cid(track: Track) -> i64 {
    bilibili::parse_episode_id(&track.source_id).filter(|_| track.provider == musea_core::provider::ids::BILIBILI).map_or(0, |(_, cid)| cid as i64)
}

/// 内置的起始推荐，不访问网络。
#[uniffi::export]
pub fn starter_picks() -> Vec<SearchItem> {
    discovery::starter_picks().into_iter().map(|row| SearchItem {
        provider: musea_core::provider::ids::BILIBILI.to_owned(),
        kind: musea_core::provider::ResourceKind::Video.code(),
        id: row.bvid.clone(),
        key: CoreTrackKey::new(musea_core::provider::ids::BILIBILI, bilibili::episode_id(&row.bvid, 0)).to_string(),
        title: row.title, author: row.author, cover: row.cover, duration: row.duration, rank: 0,
    }).collect()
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
    #[uniffi(default = None)]
    pub translation: Option<String>,
}
#[derive(Record)]
pub struct Captions {
    pub language: String,
    pub needs_login: bool,
    pub lines: Vec<Caption>,
}
impl From<musea_core::Subtitles> for Captions {
    fn from(data: musea_core::Subtitles) -> Self {
        Self {
            language: data.language,
            needs_login: data.needs_login,
            lines: data.lines.into_iter().map(|v| Caption {
                ms: v.ms as i64,
                end_ms: v.end_ms as i64,
                text: v.text,
                translation: (!v.translation.is_empty()).then_some(v.translation),
            }).collect(),
        }
    }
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

#[derive(Enum)]
pub enum CatalogKind { Daily, Recommend, Playlist, Charts, Chart }

#[uniffi::export]
pub fn saved_cache_tag(id:String, mut saved:Vec<u8>) -> String {
    let tag=musea_core::VideoSearch::saved_cache_tag(&id,&saved);
    saved.fill(0);
    tag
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

    pub fn search_source(&self, id: String, term: String, page: i32) -> Result<SearchPage, MuseaError> {
        if page < 1 { return Err(Error::InvalidInput.into()); }
        let result = self.lock()?.search_provider(&term, page as u32, &id)?;
        Ok(SearchPage { items: result.items.into_iter().map(Into::into).collect(), has_more: result.has_more })
    }

    pub fn catalog(&self, provider: String, kind: CatalogKind, key: String) -> Result<Vec<SearchItem>, MuseaError> {
        let name = match kind {
            CatalogKind::Daily => "daily", CatalogKind::Recommend => "recommend",
            CatalogKind::Playlist => "playlist", CatalogKind::Charts => "charts", CatalogKind::Chart => "chart",
        };
        Ok(self.lock()?.music_browse(&provider, name, &key)?.into_iter().map(Into::into).collect())
    }

    pub fn recommended_artists(&self, provider:String, names:Vec<String>) -> Result<Vec<SearchItem>, MuseaError> {
        Ok(self.lock()?.artist_cards(&provider, &names)?.into_iter().map(Into::into).collect())
    }

    pub fn performances(&self, provider:String, artists:Vec<String>, titles:Vec<String>, round:u32, video:bool) -> Result<Vec<SearchItem>, MuseaError> {
        Ok(self.lock()?.performances(&provider,&artists,&titles,round,video)?.into_iter().map(Into::into).collect())
    }

    pub fn music_login(&self, id:String, attempt:i64) -> Result<String, MuseaError> {
        Ok(self.lock()?.music_login(&id,attempt as u64)?)
    }
    pub fn authorization_url(&self, attempt: i64) -> Result<Option<String>, MuseaError> {
        Ok(self.lock()?.authorization_url(attempt as u64))
    }

    pub fn music_poll(&self, attempt:i64) -> Result<String, MuseaError> {
        Ok(self.lock()?.music_poll(attempt as u64)?)
    }
    pub fn music_commit(&self, attempt:i64) -> Result<String, MuseaError> {
        Ok(self.lock()?.music_commit(attempt as u64)?)
    }
    pub fn music_logout(&self, provider:String) -> Result<(), MuseaError> {
        Ok(self.lock()?.music_logout(&provider)?)
    }
    pub fn export_session(&self, provider:String) -> Result<Vec<u8>, MuseaError> {
        Ok(self.lock()?.provider_session(&provider)?)
    }
    pub fn restore_provider(&self, provider:String, mut saved:Vec<u8>) -> Result<bool, MuseaError> {
        let result=self.lock()?.restore_provider(&provider,&saved);
        saved.fill(0);
        Ok(result?)
    }

    pub fn search_videos(&self, keyword: String, page: i32) -> Result<SearchPage, MuseaError> {
        let page = self.lock()?.search_videos(&keyword, page as u32)?;
        Ok(SearchPage { items: page.items.into_iter().map(SearchItem::from).collect(), has_more: page.has_more })
    }

    /// 音乐发现：只对已登录且启用的 B 站发起请求。
    pub fn discover(&self, seed: String) -> Result<Vec<SearchItem>, MuseaError> {
        Ok(self.lock()?.discover(&seed)?.into_iter().map(SearchItem::from).collect())
    }

    /// 账号页各行（昵称、头像、登录状态）。凭证永不出现在这里。
    pub fn accounts(&self, preferred: String) -> Result<Vec<AccountRow>, MuseaError> {
        Ok(self.lock()?.accounts(&preferred)?.into_iter().map(AccountRow::from).collect())
    }

    /// 音乐 UP 主推荐：只对已登录且启用的 B 站发起请求。
    pub fn discover_artists(&self, seed: String) -> Result<Vec<Artist>, MuseaError> {
        Ok(self.lock()?.discover_artists(&seed)?.into_iter()
            .map(|v| Artist { name:v.name, tag:v.tag }).collect())
    }

    pub fn captions(&self, bvid: String, cid: i64) -> Result<Captions, MuseaError> {
        Ok(self.lock()?.subtitles(&bvid, cid as u64)?.into())
    }

    pub fn search_videos_by_provider(&self, provider: String, query: String) -> Result<Vec<SearchItem>, MuseaError> {
        Ok(self.lock()?.music_browse(&provider, "videos", &query)?.into_iter().map(SearchItem::from).collect())
    }

    pub fn live_videos(&self, provider: String, artists: Vec<String>, round: u32) -> Result<Vec<SearchItem>, MuseaError> {
        Ok(self.lock()?.live_videos(&provider, &artists, round)?.into_iter().map(SearchItem::from).collect())
    }

    pub fn music_lyrics(&self, key: String) -> Result<Captions, MuseaError> {
        Ok(self.lock()?.music_lyrics(&key)?.into())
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
