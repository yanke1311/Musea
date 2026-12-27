//! 编排层：把会话状态机、音源插件、媒体转发与存储接成一条业务链路。
//! 关键点：仅在用户请求播放（Intent::Start）时才取短时效音轨并登记令牌。
//! 取源统一通过 `ProviderRegistry` 分发到来源插件；播放器、队列、恢复机制对来源透明。
//! 播放失败后的自动恢复也在这里协调：先保住有效进度，再按预算挑选候选地址或刷新播放地址。
//! 三个插件共用这一套恢复机制，插件内部不各自实现重试。

use crate::error::Error;
use crate::media::{Failure as UpstreamFailure, MediaRouter};
use crate::provider::{self, AudioTrack, PlaybackSource, ProviderRegistry, ProviderStatus, Resolved};
use crate::provider::bilibili;
use crate::session::{Intent, PlayOrder, PlayState, QueueItem, Session, Track, TrackKey};
use crate::store::{Playlist, Snapshot, Store};
use reqwest::{Client, Url};
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tokio::runtime::Runtime;
use uuid::Uuid;

/// 自动恢复最多重新加载播放器的次数；超过后停留失败，等待用户手动重试。
const MAX_AUTO_RECOVERIES: u8 = 2;
/// 每轮恢复最多重新请求一次播放地址（签名地址可能已过期）。
const MAX_SOURCE_REFRESHES: u8 = 1;
/// 一轮恢复累计占用的上限（含重新加载），各层重试共用，不逐层叠加。
const RECOVERY_BUDGET: Duration = Duration::from_secs(15);
/// 播放进度持续正常推进达到该时长后，重新获得完整的恢复额度。
const HEALTHY_RESET_AFTER: Duration = Duration::from_secs(30);
/// 两次进度回执超过该间隔视为中间暂停过，不计入健康播放时长。
const PROGRESS_REPORT_GAP: Duration = Duration::from_secs(6);

/// 播放器上报的失败类别。由 Qt 的错误枚举映射而来，不依赖错误文本。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    Resource,
    Format,
    Network,
    AccessDenied,
    /// 代理确认数据流异常终止，播放器却按播放结束处理。
    Interrupted,
}

impl FailureKind {
    pub fn from_code(code: u8) -> Option<Self> {
        match code {
            1 => Some(Self::Resource),
            2 => Some(Self::Format),
            3 => Some(Self::Network),
            4 => Some(Self::AccessDenied),
            5 => Some(Self::Interrupted),
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            FailureKind::Resource => "resource",
            FailureKind::Format => "format",
            FailureKind::Network => "network",
            FailureKind::AccessDenied => "access_denied",
            FailureKind::Interrupted => "interrupted",
        }
    }
}

/// 用户切歌时递增，通知正在刷新播放地址的自动恢复立即放弃，不让串行 Worker 等完网络请求。
static RECOVERY_GENERATION: AtomicU64 = AtomicU64::new(0);

/// 取消进行中的自动恢复取源。由界面在用户主动切歌、移除当前曲目等操作时调用。
pub fn cancel_pending_recovery() {
    RECOVERY_GENERATION.fetch_add(1, Ordering::SeqCst);
}

/// 当前取消代次。界面报告播放器失败时带上它：Engine 处理这份报告时如果代次已经变化，
/// 说明用户在出错之后已经操作过，这次自动恢复让位给排在后面的用户操作。
pub fn recovery_generation() -> u64 {
    RECOVERY_GENERATION.load(Ordering::SeqCst)
}

/// 轮询取消代次的间隔：远小于人的操作间隔，只在等待刷新播放地址期间运行。
const CANCEL_POLL: Duration = Duration::from_millis(50);

async fn wait_for_cancel(counter: &AtomicU64, generation: u64) {
    while counter.load(Ordering::SeqCst) == generation {
        tokio::time::sleep(CANCEL_POLL).await;
    }
}

/// 当前条目这一轮连续异常的恢复状态；正常播放一段时间后整体重置。
#[derive(Debug, Default)]
struct Recovery {
    entry: Option<u64>,
    /// 本轮已自动恢复次数。
    attempts: u8,
    /// 本轮已刷新播放地址次数。
    refreshes: u8,
    /// 本条目下确认失败的地址；刷新后取得的新签名地址不在其中，不做永久黑名单。
    failed: HashSet<Url>,
    /// 本轮恢复累计占用的时间。
    spent: Duration,
    /// 当前这次恢复的开始时间，播放器就绪时计入 spent。
    started: Option<Instant>,
    /// 连续正常推进的播放时长。
    healthy: Duration,
    /// 上次进度回执的时间与位置。
    last_report: Option<(Instant, u64)>,
}

/// 选中刷新结果后直接交给新会话，不能再请求一次并用旧下标访问新列表。
enum Selection {
    Cached(usize),
    Refreshed(usize, provider::HttpMediaSource),
}

impl Recovery {
    /// 重新加载和代理重试可能重叠，已在加载计时内的等待只扣一次。
    fn charge_failure(&mut self, proxy_wait: Duration) {
        self.spent += self.started.take().map_or(proxy_wait, |start| start.elapsed());
    }

    fn reset_for(&mut self, entry: u64) {
        if self.entry != Some(entry) { *self = Recovery { entry: Some(entry), ..Recovery::default() }; }
    }
}

#[derive(Debug, Clone)]
pub struct PlaybackView {
    pub state: PlayState,
    pub session: u64,
    pub entry_id: Option<u64>,
    pub track: Option<Track>,
    pub source: String,
    pub message: String,
    pub resume_ms: u64,
    /// B 站视频第一 P 的 CID；非 B 站资源或未知时为 0。
    pub first_cid: u64,
    pub queue_changed: bool,
    pub has_next: bool,
    pub has_previous: bool,
    /// 这次加载来自自动恢复，界面据此提示「正在恢复播放」。
    pub recovering: bool,
    pub recovery_remaining_ms: u64,
}

/// 队列变更的完整结果：界面永远用 queue 整体替换，并按 stop 显式停止播放器；
/// 导航能力随快照一起发布，避免队列增删后「下一首」等按钮停留在陈旧状态。
#[derive(Debug, Clone)]
pub struct QueueSnapshot {
    pub queue: Vec<QueueItem>,
    pub duplicate_count: u64,
    pub stop: bool,
    pub clear_current: bool,
    pub has_next: bool,
    pub has_previous: bool,
}

/// 由桌面播放 Worker 独占；媒体路由单独与 HTTP 服务共享。
pub struct Engine {
    runtime: Runtime,
    client: Client,
    media: MediaRouter,
    port: u16,
    session: Session,
    store: Store,
    /// 全部音源插件。启用状态从数据库恢复，账号状态由账号会话写入。
    providers: ProviderRegistry,
    /// 当前会话登记的令牌，切歌/停止时撤销，旧地址立即失效。
    token: Option<Uuid>,
    video_token: Option<Uuid>,
    /// 当前令牌对应的媒体上下文（撤销预览等场景需要）。
    /// 当前会话恢复播放位置，仅由播放 Begin 时消费。
    resume_ms: u64,
    /// 当前令牌登记的音轨候选（按优先级）及其选中的音轨下标，恢复时优先从中挑选。
    audio_plan: Vec<AudioTrack>,
    audio_index: usize,
    /// 最近一次成功解析得到的代理请求上下文；复用缓存候选恢复时不再取源，直接沿用它。
    media_context: provider::MediaContext,
    recovery: Recovery,
    #[cfg(test)]
    audio_fixture: Option<Result<Vec<AudioTrack>, Error>>,
    /// 自动恢复刷新播放地址时返回的候选。
    #[cfg(test)]
    refresh_fixture: Option<Result<Vec<AudioTrack>, Error>>,
    #[cfg(test)]
    first_part_fixture: Option<fn(&str) -> Result<u64, Error>>,
    /// 测试用：缩短「健康播放」阈值，避免等待 30 秒。
    #[cfg(test)]
    healthy_reset_after: Option<Duration>,
}

impl Engine {
    pub fn new(data_dir: impl AsRef<Path>) -> Result<Self, Error> {
        let runtime = Runtime::new().map_err(|e| Error::Internal(e.to_string()))?;
        let client = provider::bilibili::make_client()?;
        let media = MediaRouter::new(client.clone());
        let listener = runtime
            .block_on(tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)))
            .map_err(|e| Error::Internal(e.to_string()))?;
        let port = listener.local_addr().map_err(|e| Error::Internal(e.to_string()))?.port();
        let router = media.clone().into_router();
        runtime.spawn(async move { let _ = axum::serve(listener, router).await; });

        let dir = data_dir.as_ref();
        std::fs::create_dir_all(dir).map_err(|e| Error::Storage(e.to_string()))?;
        let store = Store::open(dir.join(crate::store::DATABASE_NAME))?;
        let snap: Snapshot = store.restore()?;
        let mut session = Session::new();
        session.restore(snap.queue, snap.current_index, snap.next_entry, snap.next_session);
        session.set_play_order(store.play_order()?);
        let providers = ProviderRegistry::builtin();
        let enabled: std::collections::HashMap<String, bool> = providers.ids().into_iter()
            .map(|id| store.provider_enabled(id).map(|value| (id.to_owned(), value)))
            .collect::<Result<_, _>>()?;
        providers.set_enabled_map(&enabled);
        providers.set_playable_only(store.playable_only()?);
        session.set_sources(providers.active().iter().filter(|p| p.info().has(provider::Capability::Playback)).map(|p| p.info().id.to_owned()).collect());

        Ok(Self {
            runtime,
            client,
            media,
            port,
            session,
            store,
            providers,
            token: None,
            video_token: None,
            resume_ms: snap.progress_ms,
            audio_plan: Vec::new(),
            audio_index: 0,
            media_context: provider::MediaContext { referer: None, content_type: "application/octet-stream".to_owned() },
            recovery: Recovery::default(),
            #[cfg(test)]
            audio_fixture: None,
            #[cfg(test)]
            refresh_fixture: None,
            #[cfg(test)]
            first_part_fixture: None,
            #[cfg(test)]
            healthy_reset_after: None,
        })
    }

    pub fn restored_volume(&self) -> Result<f32, Error> {
        self.store.volume()
    }

    pub fn play_order(&self) -> PlayOrder { self.session.play_order() }

    pub fn set_play_order(&mut self, order: PlayOrder) -> Result<(), Error> {
        if self.session.play_order() != order {
            self.store.set_play_order(order)?;
            self.session.set_play_order(order);
        }
        Ok(())
    }

    /// 本次打开若执行了旧库升级，返回升级前备份的路径（供「关于」页提示降级恢复方式）。
    pub fn database_backup(&self) -> Option<String> {
        self.store.backup().map(|backup| backup.path.to_string_lossy().into_owned())
    }

    /// 全部音源插件的状态，供设置页与界面动态生成入口。
    pub fn providers(&self) -> Vec<ProviderStatus> { self.providers.status() }

    /// 启用或关闭音源插件。关闭只隐藏来源并停止新请求，不删除任何本地数据。
    pub fn set_provider_enabled(&mut self, id: &str, enabled: bool) -> Result<(), Error> {
        if !provider::is_builtin(id) { return Err(Error::Unsupported(format!("未安装的音源：{id}"))); }
        self.store.set_provider_enabled(id, enabled)?;
        self.providers.set_enabled(id, enabled);
        self.sync_sources();
        Ok(())
    }

    /// 仅切换可见范围。暂停失效来源的传输，但保留完整队列以及上次保存的断点。
    pub fn sync_sources(&mut self) {
        self.session.set_sources(self.providers.active().iter().filter(|p| p.info().has(provider::Capability::Playback)).map(|p| p.info().id.to_owned()).collect());
        if self.session.playback().track.is_some_and(|track| !self.session.visible(&track)) {
            // 串行 Worker 执行到这里时，当前引擎的取源已结束。取消由调用方在排队前发出。
            self.session.suspend();
            self.media.revoke(self.token.take());
            self.clear_preview();
            self.audio_plan.clear();
            self.recovery = Recovery::default();
        }
    }

    /// 首页问候使用的昵称来源：用户明确选择的平台优先，否则按 QQ 音乐 → 网易云 → B 站回退。
    pub fn preferred_name_provider(&self) -> Result<String, Error> {
        self.store.preferred_name_provider()
    }

    pub fn set_preferred_name_provider(&self, id: &str) -> Result<(), Error> {
        if !id.is_empty() && !provider::is_builtin(id) { return Err(Error::Unsupported(format!("未安装的音源：{id}"))); }
        self.store.set_preferred_name_provider(id)
    }

    /// 音乐现场的内置精品补充策略。
    pub fn curated_mode(&self) -> Result<String, Error> { self.store.curated_mode() }

    pub fn playable_only(&self) -> bool { self.providers.playable_only() }

    pub fn set_playable_only(&self, enabled: bool) -> Result<(), Error> {
        self.store.set_playable_only(enabled)?;
        self.providers.set_playable_only(enabled);
        Ok(())
    }

    pub fn set_curated_mode(&self, mode: &str) -> Result<(), Error> { self.store.set_curated_mode(mode) }

    /// 平台接口请求的公共部分：地址、Referer 与查询参数；超时与取消由调用方按场景附加。
    fn api_request(&self, path: &str, params: &[(&str, &str)]) -> reqwest::RequestBuilder {
        self.client.get(format!("{}{path}", provider::bilibili::api_origin())).header("Referer", provider::bilibili::referer()).query(params)
    }

    fn get_json(&self, path: &str, params: &[(&str, &str)]) -> Result<String, Error> {
        self.runtime.block_on(fetch_text(self.api_request(path, params).timeout(Duration::from_secs(15))))
    }

    fn check_link(&self, input: &str) -> Result<(), Error> {
        for id in self.providers.ids() {
            if self.providers.get(id)?.parse_link(input).is_ok() {
                self.providers.require(id, provider::Capability::LinkImport)?;
                return if id == bilibili::ID { Ok(()) } else { Err(Error::Unsupported("该平台暂不支持导入".into())) };
            }
        }
        Err(Error::InvalidInput)
    }

    /// 把链接或 BV 号对应的单个分 P 加入队列：显式 `?p=N` 导入该分 P，否则第一 P。
    pub fn open(&mut self, input: &str) -> Result<QueueSnapshot, Error> {
        let tracks = self.video_tracks(input, false)?;
        self.enqueue(tracks)
    }

    /// 视频信息与分 P 列表（B 站专属：选集面板）。
    pub fn video_parts(&self, input: &str) -> Result<(provider::bilibili::TrackMeta, Vec<provider::bilibili::PartInfo>), Error> {
        self.check_link(input)?;
        let result = self.providers.bilibili().episodes(&|p, q| self.get_json(p, q), input)?;
        if let Ok(first) = crate::source::pick_part(&result.1, 1) {
            self.store.remember_first_part(&crate::input::bvid_of(input)?, first.cid)?;
        }
        Ok(result)
    }

    fn video_tracks(&self, input: &str, all: bool) -> Result<Vec<Track>, Error> {
        self.check_link(input)?;
        let (tracks, first) = self.providers.bilibili().link_tracks(&|p, q| self.get_json(p, q), input, all)?;
        self.store.remember_first_part(&crate::input::bvid_of(input)?, first)?;
        Ok(tracks)
    }

    pub fn play_video(&mut self, input: &str) -> Result<(QueueSnapshot, PlaybackView), Error> {
        let tracks = self.video_tracks(input, true)?;
        self.enqueue_and_play(tracks)
    }

    pub fn enqueue_video(&mut self, input: &str) -> Result<(QueueSnapshot, u64), Error> {
        let tracks = self.video_tracks(input, true)?;
        let entry_id = self.session.next_entry_id();
        let snapshot = self.enqueue(tracks)?;
        Ok((snapshot, entry_id))
    }

    fn enqueue(&mut self, tracks: Vec<Track>) -> Result<QueueSnapshot, Error> {
        let mut next = self.session.clone();
        next.enqueue(tracks);
        self.persist(&next)?;
        self.session = next;
        self.queue_snapshot()
    }

    pub fn queue(&self) -> Result<Vec<QueueItem>, Error> {
        Ok(self.session.visible_queue().cloned().collect())
    }

    pub fn queue_snapshot(&self) -> Result<QueueSnapshot, Error> {
        Ok(self.snapshot(&self.session, false, false))
    }

    /// 队列快照统一在这里构造：导航能力永远与队列当前状态一致。
    fn snapshot(&self, session: &Session, stop: bool, clear_current: bool) -> QueueSnapshot {
        QueueSnapshot {
            queue: session.visible_queue().cloned().collect(),
            duplicate_count: session.duplicate_entries().len() as u64,
            stop,
            clear_current,
            has_next: session.neighbor(1, |key| self.providers.can_advance_to(key)).is_some(),
            has_previous: session.neighbor(-1, |key| self.providers.can_advance_to(key)).is_some(),
        }
    }

    pub fn playback(&self) -> Result<PlaybackView, Error> {
        Ok(self.view(&self.session))
    }

    fn view(&self, session: &Session) -> PlaybackView {
        let mut pb = session.playback();
        if pb.track.as_ref().is_some_and(|t| !session.visible(t)) { pb.track = None; pb.entry_id = None; }
        // 只有刚切歌（Loading）时才把新音源地址交给 Qt 播放；
        // Failed/Idle/Paused 返回空地址，避免把旧令牌或失效地址重新交给播放器。
        let source = if pb.state == PlayState::Loading {
            self.token.map(|t| self.media.url(self.port, t)).unwrap_or_default()
        } else {
            String::new()
        };
        // Loading 与 Failed 都停在同一条目，续播位置都要带出；
        // 只有真正切歌（next/previous/browse）或停止时才清零，重试才能回到原位置。
        let resume_ms = if matches!(pb.state, PlayState::Loading | PlayState::Failed) {
            self.resume_ms
        } else {
            0
        };
        PlaybackView {
            state: pb.state,
            session: pb.session,
            entry_id: pb.entry_id,
            first_cid: pb.track.as_ref().and_then(|track| bilibili::episode(&track.key))
                .and_then(|(bvid, _)| self.store.first_part(&bvid)).unwrap_or(0),
            queue_changed: false,
            track: pb.track,
            source,
            message: pb.message,
            resume_ms,
            has_next: session.neighbor(1, |key| self.providers.can_advance_to(key)).is_some(),
            has_previous: session.neighbor(-1, |key| self.providers.can_advance_to(key)).is_some(),
            recovering: pb.state == PlayState::Loading && self.recovery.started.is_some(),
            recovery_remaining_ms: self.recovery.started.map_or(0, |start| {
                RECOVERY_BUDGET.saturating_sub(self.recovery.spent + start.elapsed()).as_millis() as u64
            }),
        }
    }

    /// 向来源插件解析播放资源。正常加载与自动恢复刷新共用；恢复刷新的等待受剩余预算约束，
    /// 并可被用户操作取消：Worker 串行执行，不能让一次网络请求把切歌卡住。
    fn resolve_source(&self, track: &Track, refresh: bool, budget: Duration, generation: u64) -> Result<Resolved, Error> {
        #[cfg(test)]
        // 单元测试不得访问真实站点：只使用注入的结果。
        if let Some(result) = if refresh { &self.refresh_fixture } else { &self.audio_fixture } {
            let refined = self.refined_for_test(track)?;
            return result.clone().map(|tracks| Resolved {
                refined,
                source: PlaybackSource::Http(provider::HttpMediaSource { tracks, context: bilibili::media_context() }),
            });
        }
        self.providers.require(&track.key.provider, provider::Capability::Playback)?;
        if track.key.provider != bilibili::ID {
            if !provider::catalog::song_key(&track.key) { return Err(Error::InvalidInput); }
            let resolve = async {
                tokio::time::timeout(budget.min(Duration::from_secs(15)), self.providers.resolve_song(&track.key))
                    .await.map_err(|_| Error::Network("获取歌曲播放地址超时".into()))?
            };
            return self.await_cancellable(&RECOVERY_GENERATION, generation, resolve)?;
        }
        let provider = self.providers.get(&track.key.provider)?;
        let get = |path: &str, params: &[(&str, &str)]| {
            let request = self.api_request(path, params).timeout(if refresh { budget } else { Duration::from_secs(15) });
            if refresh { self.await_cancellable(&RECOVERY_GENERATION, generation, fetch_text(request)).and_then(|body| body) }
            else { self.runtime.block_on(fetch_text(request)) }
        };
        provider.resolve(track, refresh, &get)
    }

    /// 测试用：历史未指定分 P 的收藏，用注入的解析器得到第一 P。
    #[cfg(test)]
    fn refined_for_test(&self, track: &Track) -> Result<Option<TrackKey>, Error> {
        let Some(resolve) = self.first_part_fixture else { return Ok(None) };
        let Some((bvid, 0)) = bilibili::episode(&track.key) else { return Ok(None) };
        let cid = resolve(&bvid)?;
        if cid == 0 { return Err(Error::NoPart); }
        Ok(Some(TrackKey::new(provider::ids::BILIBILI, bilibili::episode_id(&bvid, cid))))
    }

    /// 在 Worker 线程上等待一个网络请求，直到它结束或取消代次变化；请求 future 被丢弃即断开连接。
    fn await_cancellable<T>(&self, counter: &AtomicU64, generation: u64, wait: impl std::future::Future<Output = T>) -> Result<T, Error> {
        self.runtime.block_on(async {
            tokio::select! {
                output = wait => Ok(output),
                _ = wait_for_cancel(counter, generation) => Err(Error::Network("播放地址刷新已取消".into())),
            }
        })
    }

    /// 视频预览（B 站专属）：只有当前播放的正是这一分 P 时才转发画面。
    pub fn publish_preview(&mut self, bvid: &str, cid: u64, source: &str) -> Result<String, Error> {
        self.providers.require(bilibili::ID, provider::Capability::Video)?;
        let playback = self.session.playback();
        let Some(key) = playback.track.map(|track| track.key).filter(|key| key.provider == provider::ids::BILIBILI) else { return Err(Error::NoVideo) };
        if bilibili::episode(&key) != Some((bvid.to_owned(), cid)) { return Err(Error::NoVideo); }
        let url = reqwest::Url::parse(source).ok().filter(crate::source::allowed_media).ok_or(Error::NoVideo)?;
        let token = self.media.register_video(url, bilibili::media_context()).map_err(Error::Internal)?;
        self.media.revoke(self.video_token.replace(token));
        Ok(self.media.video_url(self.port, token))
    }

    pub fn clear_preview(&mut self) { self.media.revoke(self.video_token.take()); }

    /// 先提交恢复位置，再变更内存会话与音源；数据库失败时保留原播放。
    fn transition(&mut self, change: impl FnOnce(&mut Session) -> Result<Intent, Error>) -> Result<PlaybackView, Error> {
        self.transition_with(change, None)
    }

    /// `recovery` 是自动恢复预选的音源与本轮恢复的截止时间，直接交给登记音源的那一步。
    fn transition_with(
        &mut self,
        change: impl FnOnce(&mut Session) -> Result<Intent, Error>,
        recovery: Option<(Selection, Instant)>,
    ) -> Result<PlaybackView, Error> {
        let mut next = self.session.clone();
        let intent = change(&mut next)?;
        if matches!(intent, Intent::None) {
            return self.playback();
        }
        let resume = match &intent {
            Intent::Start { entry_id, resume: true, .. } if self.session.current_entry() == Some(*entry_id) => self.resume_ms,
            _ => 0,
        };
        self.store.save_playback(next.current_index(), next.next_session_id(), resume)?;
        self.commit_transition(next, intent, resume, recovery)
    }

    fn commit_transition(
        &mut self,
        next: Session,
        intent: Intent,
        resume: u64,
        recovery: Option<(Selection, Instant)>,
    ) -> Result<PlaybackView, Error> {
        self.session = next;
        self.resume_ms = resume;
        self.media.revoke(self.token.take());
        let mut queue_changed = false;
        if let Intent::Start { session, entry_id, track, .. } = intent {
            let result = (|| {
                let (index, plan, deadline) = match recovery {
                    Some((Selection::Cached(index), end)) => (index, None, Some(end)),
                    Some((Selection::Refreshed(index, plan), end)) => (index, Some(plan), Some(end)),
                    None => {
                        self.recovery = Recovery::default();
                        self.audio_plan.clear();
                        let resolved = self.resolve_source(&track, false, RECOVERY_BUDGET, recovery_generation())?;
                        if let Some(key) = resolved.refined.filter(|key| *key != track.key) {
                            self.adopt_refined(entry_id, key)?;
                            queue_changed = true;
                        }
                        let PlaybackSource::Http(plan) = resolved.source else {
                            return Err(Error::Unsupported("当前客户端暂不支持该来源的播放方式".into()));
                        };
                        (0, Some(plan), None)
                    }
                };
                if let Some(plan) = plan {
                    self.audio_plan = plan.tracks;
                    self.media_context = plan.context;
                }
                self.install_source(session, &track, index, deadline)
            })();
            match result {
                Ok(()) => {}
                Err(error) => { self.session.on_failed(session, &error.user_message()); }
            }
        }
        let mut playback = self.playback()?;
        playback.queue_changed = queue_changed;
        Ok(playback)
    }

    /// 用解析后更精确的资源身份替换队列里的条目并持久化；进度随同一事务保留。
    fn adopt_refined(&mut self, entry_id: u64, key: TrackKey) -> Result<(), Error> {
        let mut next = self.session.clone();
        let Some(index) = next.queue().iter().position(|item| item.entry_id == entry_id) else { return Ok(()) };
        next.replace_track(entry_id, Track { key: key.clone(), ..next.queue()[index].track.clone() });
        self.persist_with_progress(&next, Some(self.resume_ms))?;
        self.session = next;
        if let Some((bvid, cid)) = bilibili::episode(&key) {
            self.store.remember_first_part(&bvid, cid)?;
        }
        Ok(())
    }

    /// 为新会话登记音源。自动恢复使用预选的候选、避开失败地址，并带上本轮恢复的截止时间；
    /// 其他加载重新解析并开启新一轮。
    fn install_source(&mut self, session: u64, track: &Track, index: usize, deadline: Option<Instant>) -> Result<(), Error> {
        let audio = self.audio_plan.get(index).ok_or(Error::NoAudio)?;
        let candidates = audio.urls.iter().filter(|url| !self.recovery.failed.contains(url)).cloned().collect();
        let token = self.media.register_until(candidates, deadline, self.media_context.clone()).map_err(Error::Internal)?;
        eprintln!(
            "[engine] audio source registered session={} entry_id={} provider={} source_id={} track={} bandwidth={} hosts=[{}]",
            session, self.session.current_entry().unwrap_or(0), track.key.provider, track.key.source_id,
            audio.id.unwrap_or(0), audio.bandwidth,
            audio.urls.iter().filter_map(|url| url.host_str()).collect::<Vec<_>>().join(",")
        );
        self.audio_index = index;
        self.token = Some(token);
        Ok(())
    }

    /// persist 只返回错误，不吞写库失败。
    fn persist(&self, session: &Session) -> Result<(), Error> {
        self.persist_with_progress(session, None)
    }

    fn persist_with_progress(&self, session: &Session, progress: Option<u64>) -> Result<(), Error> {
        self.store.save_queue(
            session.queue(),
            session.current_index(),
            session.next_entry_id(),
            session.next_session_id(),
            progress,
        )
    }

    pub fn play(&mut self, entry_id: u64) -> Result<PlaybackView, Error> {
        self.transition(|state| state.play_entry(entry_id))
    }

    pub fn next(&mut self) -> Result<PlaybackView, Error> {
        let providers = self.providers.clone();
        self.transition(|state| Ok(state.navigate(1, |key| providers.can_advance_to(key))))
    }

    pub fn previous(&mut self) -> Result<PlaybackView, Error> {
        let providers = self.providers.clone();
        self.transition(|state| Ok(state.navigate(-1, |key| providers.can_advance_to(key))))
    }

    pub fn retry(&mut self) -> Result<PlaybackView, Error> {
        if let Some(track) = self.session.playback().track {
            self.providers.require(&track.key.provider, provider::Capability::Playback)?;
        }
        self.transition(|state| Ok(state.retry()))
    }

    /// 移除条目：先落盘再执行停播；写库失败回滚内存，队列与界面保持一致。
    pub fn remove(&mut self, entry_id: u64) -> Result<QueueSnapshot, Error> {
        let mut next = self.session.clone();
        let (changed, intent) = next.remove(entry_id);
        let stop = matches!(intent, Intent::Stop { .. });
        if changed {
            self.persist_with_progress(&next, stop.then_some(0))?;
            self.session = next;
            if stop {
                self.resume_ms = 0;
                self.media.revoke(self.token.take());
                self.audio_plan.clear();
                self.recovery = Recovery::default();
            }
        }
        Ok(self.snapshot(&self.session, stop, stop))
    }

    pub fn remove_duplicates(&mut self) -> Result<QueueSnapshot, Error> {
        let mut next = self.session.clone();
        if next.remove_duplicates() {
            self.persist(&next)?;
            self.session = next;
        }
        self.queue_snapshot()
    }

    pub fn ready(&mut self, session: u64) -> Result<PlaybackView, Error> {
        let fresh = self.session.is_current(session) && self.recovery.started.is_none()
            && self.session.playback().state == PlayState::Loading;
        self.session.on_ready(session);
        self.settle_recovery_start(session);
        // 只记真实开始的播放；自动断流恢复同一条目不新增历史（同一资源只保留最后一次时间）。
        if fresh && let Some(track) = self.session.playback().track {
            let _ = self.store.note_played(&track);
        }
        self.playback()
    }

    /// 播放器已在断点就绪：这次恢复到此结束。用户想保持暂停就保持暂停，之后的暂停时长不算恢复耗时。
    /// 重新加载期间的代理等待已经计入墙钟时间，只结算一次。
    fn settle_recovery_start(&mut self, session: u64) {
        if !self.session.is_current(session) { return; }
        if let Some(started) = self.recovery.started.take() {
            self.recovery.spent += started.elapsed();
            self.media.release_deadline(self.token);
            self.media.reset_effort(self.token);
            eprintln!(
                "[engine] player recovered session={session} entry_id={} attempts={} spent_ms={}",
                self.session.current_entry().unwrap_or(0), self.recovery.attempts, self.recovery.spent.as_millis()
            );
        }
    }

    /// 播放器报告失败：先保住有效进度，再决定自动恢复还是停留失败。
    /// `position_ms` 是界面内存中最后有效的播放位置（没有采样时就是要恢复到的断点）；
    /// 播放器出错后自身进度已归零，不可信。`generation` 是界面发出这份报告时的取消代次。
    pub fn report_failure(
        &mut self,
        session: u64,
        kind: FailureKind,
        reason: &str,
        position_ms: u64,
        generation: u64,
    ) -> Result<PlaybackView, Error> {
        let pb = self.session.playback();
        let (Some(entry_id), Some(track)) = (pb.entry_id, pb.track) else { return self.playback(); };
        if pb.session != session || matches!(pb.state, PlayState::Idle | PlayState::Failed) {
            return self.playback();
        }
        // 进度必须在旧会话仍接受进度时写入：进入 Failed 后不再接受。0 也是有效位置（用户可能刚拖回开头）。
        if self.session.accepts_progress(session) || self.recovery.started.is_some() {
            self.store.set_progress(position_ms)?;
            self.resume_ms = position_ms;
        }
        // 先按条目归零这一轮，再把代理记录的失败地址并入，避免被归零清掉。
        self.recovery.reset_for(entry_id);
        let outcome = self.token.and_then(|token| self.media.outcome(&token)).unwrap_or_default();
        // 错误状态、连不上、续传校验不过说明节点不可用；传输中途的读取中断是瞬时的，
        // 重新加载同一地址即可，不把它记成失败地址。
        self.recovery.failed.extend(outcome.failures.iter()
            .filter(|(_, failure)| matches!(failure, UpstreamFailure::Status(_) | UpstreamFailure::Connect | UpstreamFailure::Validator))
            .map(|(url, _)| url.clone()));
        eprintln!(
            "[engine] player failed session={session} entry_id={entry_id} provider={} source_id={} kind={} reason={} position_ms={position_ms} upstream_failures={} interrupted={}",
            track.key.provider, track.key.source_id, kind.label(), sanitize_reason(reason), outcome.failures.len(), outcome.interrupted.is_some()
        );
        if kind == FailureKind::AccessDenied {
            return self.stay_failed(session, "当前音频暂无播放权限");
        }
        self.recovery.charge_failure(outcome.recovery_spent);
        // 出错之后用户已经切歌或重试：自动恢复让位，紧接着执行的用户操作会接管。
        if generation != recovery_generation() {
            eprintln!("[engine] auto recovery skipped session={session} entry_id={entry_id} reason=user_action");
            return self.stay_failed(session, &give_up_message(kind, &outcome, None));
        }
        if self.recovery.attempts >= MAX_AUTO_RECOVERIES || self.recovery.spent >= RECOVERY_BUDGET {
            eprintln!(
                "[engine] auto recovery stopped session={session} entry_id={entry_id} reason=budget attempts={} spent_ms={}",
                self.recovery.attempts, self.recovery.spent.as_millis()
            );
            return self.stay_failed(session, &give_up_message(kind, &outcome, None));
        }
        // 格式错误：换一条音轨，避免反复请求同一份资源。
        if kind == FailureKind::Format && let Some(current) = self.audio_plan.get(self.audio_index) {
            self.recovery.failed.extend(current.urls.iter().cloned());
        }
        // 从决定恢复的那一刻开始计时，刷新播放地址的耗时也在预算之内；之后的换节点与续传都不得超出截止时间。
        let started = Instant::now();
        self.recovery.started = Some(started);
        let deadline = started + RECOVERY_BUDGET.saturating_sub(self.recovery.spent);
        let selection = self.pick_recovery_plan(&track, generation);
        // 刷新期间用户已经操作：迟到的结果不应用。
        if generation != recovery_generation() {
            eprintln!("[engine] auto recovery skipped session={session} entry_id={entry_id} reason=user_action");
            return self.stay_failed(session, &give_up_message(kind, &outcome, None));
        }
        let selection = match selection {
            Ok(Some(selection)) => selection,
            Ok(None) => {
                eprintln!("[engine] auto recovery stopped session={session} entry_id={entry_id} reason=no_candidates");
                return self.stay_failed(session, &give_up_message(kind, &outcome, None));
            }
            Err(error) => {
                eprintln!("[engine] auto recovery stopped session={session} entry_id={entry_id} reason=refresh_failed");
                return self.stay_failed(session, &give_up_message(kind, &outcome, Some(&error)));
            }
        };
        self.recovery.attempts += 1;
        // 一轮内的健康播放必须连续：新的恢复开始，重新计算。
        self.recovery.healthy = Duration::ZERO;
        self.recovery.last_report = None;
        eprintln!("[engine] auto recovery session={session} entry_id={entry_id} attempt={} resume_ms={}", self.recovery.attempts, self.resume_ms);
        self.transition_with(|state| Ok(state.retry()), Some((selection, deadline)))
    }

    /// 为恢复挑选候选：优先当前音轨的剩余地址，其次其他音轨；都用尽后刷新一次播放地址。
    /// `Ok(None)` 表示没有剩余候选，`Err` 是刷新播放地址本身失败的原因。
    fn pick_recovery_plan(&mut self, track: &Track, generation: u64) -> Result<Option<Selection>, Error> {
        if let Some(index) = Self::choose_track(&self.audio_plan, self.audio_index, &self.recovery.failed) {
            return Ok(Some(Selection::Cached(index)));
        }
        if self.recovery.refreshes >= MAX_SOURCE_REFRESHES || self.recovery.spent >= RECOVERY_BUDGET {
            return Ok(None);
        }
        // 刷新无论成败都占用这一次机会。
        self.recovery.refreshes += 1;
        let elapsed = self.recovery.started.map_or(Duration::ZERO, |started| started.elapsed());
        let budget = RECOVERY_BUDGET.saturating_sub(self.recovery.spent + elapsed);
        let Resolved { source: PlaybackSource::Http(refreshed), .. } = self.resolve_source(track, true, budget, generation)?
            else { return Ok(None) };
        let plan = &refreshed.tracks;
        // 接口刚返回的地址里，签名更新过的自然不在失败记录中；与本轮已确认失败的完全相同的地址不再重复尝试。
        let current = self.audio_plan.get(self.audio_index).and_then(|candidate| candidate.id);
        let preferred = plan.iter().position(|candidate| current.is_some_and(|id| candidate.id == Some(id))).unwrap_or(0);
        eprintln!(
            "[engine] source refreshed tracks={} preferred={} hosts=[{}]",
            plan.len(),
            preferred,
            plan.get(preferred).map(|candidate| candidate.urls.iter().filter_map(|url| url.host_str()).collect::<Vec<_>>().join(",")).unwrap_or_default()
        );
        Ok(Self::choose_track(plan, preferred, &self.recovery.failed).map(|i| Selection::Refreshed(i, refreshed)))
    }

    /// 从 `preferred` 开始轮转，找第一条还有未失败地址的音轨，尽量保持音质不变。
    fn choose_track(plan: &[AudioTrack], preferred: usize, failed: &HashSet<Url>) -> Option<usize> {
        (preferred..preferred + plan.len())
            .map(|index| index % plan.len())
            .find(|index| plan[*index].urls.iter().any(|url| !failed.contains(url)))
    }

    /// 停留在当前条目并给出用户可理解的提示，等待手动重试。
    fn stay_failed(&mut self, session: u64, message: &str) -> Result<PlaybackView, Error> {
        self.recovery.started = None;
        // 不再自动恢复：旧地址立即失效，手动重试会重新取源。
        self.media.revoke(self.token.take());
        self.session.on_failed(session, message);
        self.playback()
    }

    /// 播放器报告播完。代理确认数据流异常终止且远未到末尾时，按断流恢复而不是推进队列，
    /// 避免提前断流被误判为自然结束而切到下一首。
    pub fn ended_at(&mut self, session: u64, position_ms: u64, duration_ms: u64, generation: u64) -> Result<PlaybackView, Error> {
        let interrupted = self.token.and_then(|token| self.media.outcome(&token)).and_then(|outcome| outcome.interrupted);
        let pb = self.session.playback();
        if pb.session == session && pb.state != PlayState::Failed && interrupted.is_some()
            && (duration_ms == 0 || position_ms + 2000 < duration_ms)
        {
            return self.report_failure(session, FailureKind::Interrupted, "stream interrupted", position_ms, generation);
        }
        let providers = self.providers.clone();
        self.transition(|state| Ok(state.on_ended_if(session, |key| providers.can_advance_to(key))))
    }

    /// 进度持续正常推进达阈值后，重新获得完整的恢复额度。暂停期间的间隔不计入。
    fn note_progress(&mut self, ms: u64) {
        let now = Instant::now();
        if let Some((at, last)) = self.recovery.last_report {
            let gap = now.duration_since(at);
            if ms > last && gap <= PROGRESS_REPORT_GAP {
                self.recovery.healthy += gap;
                if self.recovery.healthy >= self.healthy_limit() {
                    self.media.reset_effort(self.token);
                    self.recovery = Recovery::default();
                }
            }
        }
        self.recovery.last_report = Some((now, ms));
    }

    pub fn failed(&mut self, session: u64, reason: &str) -> Result<PlaybackView, Error> {
        self.session.on_failed(session, reason);
        self.playback()
    }

    fn healthy_limit(&self) -> Duration {
        #[cfg(test)]
        { self.healthy_reset_after.unwrap_or(HEALTHY_RESET_AFTER) }
        #[cfg(not(test))]
        { HEALTHY_RESET_AFTER }
    }

    pub fn pause(&mut self, session: u64, paused: bool) -> Result<PlaybackView, Error> {
        self.session.on_pause(session, paused);
        // 就绪回执可能是「停在断点、保持暂停」：恢复到这一步即告完成，不必等真正出声。
        self.settle_recovery_start(session);
        self.playback()
    }

    pub fn ended(&mut self, session: u64) -> Result<PlaybackView, Error> {
        let providers = self.providers.clone();
        self.transition(|state| Ok(state.on_ended_if(session, |key| providers.can_advance_to(key))))
    }

    pub fn save_playlist(&self, name: &str) -> Result<i64, Error> {
        let tracks: Vec<Track> = self.session.visible_queue().map(|e| e.track.clone()).collect();
        self.store.save_playlist(name, &tracks)
    }

    pub fn playlists(&self) -> Result<Vec<Playlist>, Error> { self.store.playlists() }

    pub fn load_playlist(&mut self, id: i64) -> Result<QueueSnapshot, Error> {
        let tracks: Vec<_> = self.store.playlist_tracks(id)?.into_iter().filter(|t| self.session.visible(t)).collect();
        if tracks.is_empty() { return Err(Error::NoData); }
        self.enqueue(tracks)
    }

    pub fn delete_playlist(&self, id: i64) -> Result<(), Error> { self.store.delete_playlist(id) }

    pub fn add_favorite(&self, track: &Track) -> Result<(), Error> { self.store.add_favorite(track) }
    pub fn remove_favorite(&self, key: &TrackKey) -> Result<(), Error> { self.store.remove_favorite(key) }
    pub fn favorites(&self) -> Result<Vec<Track>, Error> { Ok(self.store.favorites()?.into_iter().filter(|t| self.session.visible(t)).collect()) }
    pub fn is_favorite(&self, key: &TrackKey) -> Result<bool, Error> { self.store.is_favorite(key) }

    /// 最近播放，最近的在前。只读本地，不发网络请求。
    pub fn recent(&self, limit: usize) -> Result<Vec<Track>, Error> {
        Ok(self.store.recent(crate::store::RECENT_LIMIT)?.into_iter().filter(|t| self.session.visible(t)).take(limit).collect())
    }

    pub fn play_recent(&mut self, key: &TrackKey) -> Result<(QueueSnapshot, PlaybackView), Error> {
        let row = self.recent(crate::store::RECENT_LIMIT)?.into_iter().find(|r| r.key == *key).ok_or(Error::NoData)?;
        self.play_library_track(row)
    }

    /// 播放一条收藏，优先复用队列里已有的同一资源。
    pub fn play_favorite(&mut self, key: &TrackKey) -> Result<(QueueSnapshot, PlaybackView), Error> {
        let row = self.favorites()?.into_iter().find(|row| row.key == *key).ok_or(Error::NoData)?;
        self.play_library_track(row)
    }

    fn validate_catalog(&self, tracks: &[Track]) -> Result<(), Error> {
        if tracks.is_empty() { return Err(Error::NoData); }
        for track in tracks {
            if !provider::catalog::song_key(&track.key) || track.title.trim().is_empty() { return Err(Error::InvalidInput); }
            self.providers.require(&track.key.provider, provider::Capability::Playback)?;
        }
        Ok(())
    }

    pub fn enqueue_catalog(&mut self, track: Track) -> Result<QueueSnapshot, Error> {
        self.validate_catalog(std::slice::from_ref(&track))?;
        self.sync_sources();
        self.enqueue(vec![track])
    }

    pub fn play_songs(&mut self, mut tracks: Vec<Track>) -> Result<(QueueSnapshot, PlaybackView), Error> {
        self.validate_catalog(&tracks)?;
        self.sync_sources();
        // 单曲复用已在队列中的条目，整组播放则保留列表顺序。
        if tracks.len() == 1 { return self.play_library_track(tracks.remove(0)); }
        self.enqueue_and_play(tracks)
    }

    fn play_library_track(&mut self, row: Track) -> Result<(QueueSnapshot, PlaybackView), Error> {
        let track = self.resolve_favorite(row);
        if let Some((bvid, cid)) = bilibili::episode(&track.key)
            && cid != 0 && self.store.first_part(&bvid) == Some(cid) {
            self.store.remember_first_part(&bvid, cid)?;
        }
        let existing = self.session.queue().iter().find(|row| row.track.key == track.key).map(|row| row.entry_id);
        if let Some(entry) = existing {
            let playback = self.play(entry)?;
            return Ok((self.queue_snapshot()?, playback));
        }
        self.enqueue_and_play(vec![track])
    }

    pub fn play_all_favorites(&mut self) -> Result<(QueueSnapshot, PlaybackView), Error> {
        self.play_favorites_from("")
    }

    pub fn play_favorites_from(&mut self, provider: &str) -> Result<(QueueSnapshot, PlaybackView), Error> {
        let tracks = self.favorites()?.into_iter().filter(|row| provider.is_empty() || row.key.provider == provider)
            .map(|row| self.resolve_favorite(row)).collect();
        self.enqueue_and_play(tracks)
    }

    /// 历史上未指定分 P 的收藏（`BV:0`）：有第一 P 缓存就落到具体分 P；没有则原样保留，
    /// 播放时再由 B 站插件解析（见 `BilibiliProvider::resolve` 的 `refined`），解析不了就如实报错。
    fn resolve_favorite(&self, row: Track) -> Track {
        let Some((bvid, 0)) = bilibili::episode(&row.key) else { return row };
        match self.first_part_of(&bvid).filter(|cid| *cid != 0) {
            Some(cid) => Track { key: TrackKey::new(provider::ids::BILIBILI, bilibili::episode_id(&bvid, cid)), ..row },
            None => row,
        }
    }

    /// 第一 P 的 CID：优先本地缓存；测试里用注入的解析器。
    fn first_part_of(&self, bvid: &str) -> Option<u64> {
        #[cfg(test)]
        if let Some(resolve) = self.first_part_fixture { return resolve(bvid).ok(); }
        self.store.first_part(bvid)
    }

    fn enqueue_and_play(&mut self, tracks: Vec<Track>) -> Result<(QueueSnapshot, PlaybackView), Error> {
        let mut next = self.session.clone();
        let added = next.enqueue(tracks);
        let intent = next.play_entry(added.first().ok_or(Error::NoData)?.entry_id)?;
        // Queue and first selection commit together, before changing the active route or memory.
        self.persist_with_progress(&next, Some(0))?;
        let playback = self.commit_transition(next, intent, 0, None)?;
        Ok((self.queue_snapshot()?, playback))
    }

    pub fn restore(&self) -> Result<Vec<QueueItem>, Error> {
        self.queue()
    }

    pub fn has_next(&self) -> Result<bool, Error> {
        Ok(self.session.neighbor(1, |key| self.providers.can_advance_to(key)).is_some())
    }
    pub fn has_previous(&self) -> Result<bool, Error> {
        Ok(self.session.neighbor(-1, |key| self.providers.can_advance_to(key)).is_some())
    }

    /// 进度回执必须携带会话号：迟到的旧回执不得覆盖新条目的进度。
    /// 会话号为 0（空闲/重启未播放）时不落盘。
    pub fn set_progress(&mut self, session: u64, ms: u64) -> Result<(), Error> {
        if self.session.accepts_progress(session) {
            self.store.set_progress(ms)?;
            self.resume_ms = ms;
            self.note_progress(ms);
        }
        Ok(())
    }

    /// 桌面端用户指定的断点可在加载或失败时保存；普通播放器采样仍只允许播放或暂停状态。
    pub fn save_seek(&mut self, session: u64, ms: u64) -> Result<(), Error> {
        if self.session.is_current(session) {
            self.store.set_progress(ms)?;
            self.resume_ms = ms;
        }
        Ok(())
    }
    pub fn set_volume(&self, volume: f32) -> Result<(), Error> { self.store.set_volume(volume) }

    /// 测试专用：注入写库失败、直接读写进度。
    #[cfg(test)]
    pub fn core_store(&self) -> &Store { &self.store }
}

/// 放弃自动恢复时给用户的提示。不展示 FFmpeg 或 HTTP 的原始错误文本。
/// `refresh` 是刷新播放地址本身失败的原因。
fn give_up_message(kind: FailureKind, outcome: &crate::media::Outcome, refresh: Option<&Error>) -> String {
    if let Some(error) = refresh {
        // 刷新本身失败时保留真实原因：权限、登录、来源关闭都不能说成网络异常。
        return match error {
            Error::Network(_) => "网络异常，点击播放重试".into(),
            Error::Platform(-403, _) => "当前音频暂无播放权限".into(),
            Error::PermissionDenied => Error::PermissionDenied.user_message(),
            Error::PreviewOnly => Error::PreviewOnly.user_message(),
            Error::LoginRequired(_) | Error::LoginExpired(_) | Error::ProviderDisabled(_) => error.user_message(),
            Error::Unsupported(_) => error.user_message(),
            _ => "音源暂不可用，请重试".into(),
        };
    }
    match kind {
        FailureKind::AccessDenied => "当前音频暂无播放权限".into(),
        FailureKind::Format => "暂不支持该音频格式".into(),
        _ if network_trouble(kind, outcome) || kind == FailureKind::Network => "网络异常，点击播放重试".into(),
        _ => "音源暂不可用，请重试".into(),
    }
}

/// 断流与瞬时性的上游故障更像网络问题，而不是音源本身不可用。
fn network_trouble(kind: FailureKind, outcome: &crate::media::Outcome) -> bool {
    kind == FailureKind::Interrupted
        || outcome.interrupted.as_ref().is_some_and(|interrupt| !matches!(interrupt.failure, UpstreamFailure::Status(_) | UpstreamFailure::Validator))
        || outcome.failures.iter().any(|(_, failure)| matches!(failure, UpstreamFailure::Connect | UpstreamFailure::Read | UpstreamFailure::Truncated))
}

/// 发送请求并取出文本；HTTP 错误状态与传输错误统一归为 `Error::Network`。
async fn fetch_text(request: reqwest::RequestBuilder) -> Result<String, Error> {
    request
        .send()
        .await
        .map_err(|error| Error::Network(error.to_string()))?
        .error_for_status()
        .map_err(|error| Error::Network(error.to_string()))?
        .text()
        .await
        .map_err(|error| Error::Network(error.to_string()))
}

/// 播放器错误文本可能带着本地代理地址（含令牌）或上游地址；写日志前去掉所有 URL 并截断。
fn sanitize_reason(reason: &str) -> String {
    let mut text = String::new();
    for word in reason.split_whitespace() {
        if !text.is_empty() { text.push(' '); }
        text.push_str(if word.contains("://") { "[url]" } else { word });
    }
    let mut cut = text.len().min(200);
    while !text.is_char_boundary(cut) { cut -= 1; }
    text.truncate(cut);
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::mock_cdn::{Reply, closed_port, node};

    #[test]
    fn state_and_playback_view_are_consistent() {
        let mut s = Session::new();
        assert_eq!(s.playback().state, PlayState::Idle);
        let items = s.enqueue(vec![track(1)]);
        let intent = s.play_entry(items[0].entry_id).unwrap();
        assert!(matches!(intent, Intent::Start { .. }));
        assert_eq!(s.playback().state, PlayState::Loading);
    }

    fn test_engine(path: impl AsRef<std::path::Path>) -> Result<Engine, Error> {
        let mut engine = Engine::new(path)?;
        engine.providers.set_account(bilibili::ID, provider::AccountState::SignedIn);
        engine.sync_sources();
        Ok(engine)
    }

    const BVID: &str = "BV1na4y1V7so";

    fn track(cid: u64) -> Track {
        Track {
            key: TrackKey::new(provider::ids::BILIBILI, bilibili::episode_id(BVID, cid)),
            title: format!("曲{cid}"), artist: "UP".into(), cover: String::new(), album: None, duration_ms: None,
        }
    }
    /// 条目的 B 站 CID，便于按分 P 断言。
    fn cid(track: &Track) -> u64 { bilibili::episode(&track.key).map_or(0, |(_, cid)| cid) }

    /// 一条音轨的候选地址（按优先级）。
    fn audio(id: u64, urls: &[&str]) -> AudioTrack {
        AudioTrack { id: Some(id), bandwidth: id, codecs: None, urls: urls.iter().map(|url| url.parse().unwrap()).collect() }
    }
    fn single(url: &str) -> Result<Vec<AudioTrack>, Error> {
        Ok(vec![audio(64, &[url])])
    }
    /// 通过引擎自带的本地代理请求当前音源，让代理层真实地记录上游故障。
    fn fetch_source(engine: &mut Engine) -> Result<Vec<u8>, String> {
        let url = engine.media.url(engine.port, engine.token.unwrap());
        engine.runtime.block_on(async {
            reqwest::Client::new().get(&url).send().await.map_err(|error| error.to_string())?
                .error_for_status().map_err(|error| error.to_string())?
                .bytes().await.map(|bytes| bytes.to_vec()).map_err(|error| error.to_string())
        })
    }
    fn current_url(engine: &Engine) -> Url {
        engine.media.lookup(&engine.token.unwrap()).unwrap().0
    }

    #[test]
    fn enqueue_and_play_preserves_duplicate_identity_even_when_audio_fails() {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = test_engine(dir.path()).unwrap();
        engine.audio_fixture = Some(Err(Error::NoAudio));
        let (queue, playback) = engine.enqueue_and_play(vec![track(1), track(1)]).unwrap();
        assert_eq!(queue.duplicate_count, 1);
        assert_eq!(playback.entry_id, Some(queue.queue[0].entry_id));
        assert_eq!(playback.state, PlayState::Failed);
        assert!(queue.has_next);
        assert!(engine.remove(queue.queue[0].entry_id).unwrap().clear_current);
        assert!(engine.playback().unwrap().track.is_none());
    }

    #[test]
    fn signed_out_import_does_not_modify_queue_or_contact_a_provider() {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = Engine::new(dir.path()).unwrap();
        assert!(matches!(engine.open(BVID), Err(Error::LoginRequired(_))));
        assert!(matches!(engine.open("https://music.163.com/song?id=42"), Err(Error::Unsupported(_))));
        assert!(matches!(engine.open("https://y.qq.com/n/ryqq/songDetail/test"), Err(Error::Unsupported(_))));
        assert!(engine.store.restore().unwrap().queue.is_empty());
    }

    #[test]
    fn stale_ready_does_not_record_the_new_track() {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = test_engine(dir.path()).unwrap();
        engine.audio_fixture = Some(single("https://cdn.bilivideo.com/test.m4s"));
        let queue = engine.enqueue(vec![track(1), track(2)]).unwrap().queue;
        let old = engine.play(queue[0].entry_id).unwrap();
        let new = engine.next().unwrap();
        engine.ready(old.session).unwrap();
        assert!(engine.recent(5).unwrap().is_empty());
        engine.ready(new.session).unwrap();
        assert_eq!(engine.recent(5).unwrap(), vec![track(2)]);
    }

    #[test]
    fn hidden_sources_keep_queue_positions_and_progress() {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = test_engine(dir.path()).unwrap();
        engine.audio_fixture = Some(single("https://cdn.bilivideo.com/test.m4s"));
        let unavailable = Track { key: TrackKey::new("qqmusic", "42"), ..track(3) };
        let rows = engine.enqueue(vec![track(1), unavailable, track(2)]).unwrap().queue;
        assert_eq!(rows.len(), 2);
        engine.play(rows[0].entry_id).unwrap();
        let next = engine.next().unwrap();
        assert_eq!(next.entry_id, Some(rows[1].entry_id));
        engine.ready(next.session).unwrap();
        engine.set_progress(next.session, 4578).unwrap();
        let before = engine.store.restore().unwrap();
        engine.set_provider_enabled(bilibili::ID, false).unwrap();
        assert!(engine.queue().unwrap().is_empty());
        assert!(engine.playback().unwrap().track.is_none());
        assert!(engine.token.is_none());
        engine.set_provider_enabled(bilibili::ID, true).unwrap();
        assert_eq!(engine.queue().unwrap(), rows);
        assert_eq!(engine.store.restore().unwrap(), before);
        assert_eq!(engine.play(rows[1].entry_id).unwrap().resume_ms, 4578);
    }

    #[test]
    fn catalog_switch_seek_and_sign_out() {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = test_engine(dir.path()).unwrap();
        for id in ["qqmusic", "netease"] {
            engine.providers.set_account(id, provider::AccountState::SignedIn);
        }
        engine.sync_sources();
        engine.audio_fixture = Some(single("https://local.invalid/fixture.mp3"));
        let qq = Track { key: TrackKey::new("qqmusic", "mid42"), ..track(1) };
        let cloud = Track { key: TrackKey::new("netease", "42"), ..track(2) };
        let (_, first) = engine.play_songs(vec![qq.clone(), cloud.clone()]).unwrap();
        engine.ready(first.session).unwrap();
        engine.set_progress(first.session, 3800).unwrap();
        let (_, second) = engine.play_songs(vec![cloud.clone()]).unwrap();
        assert_eq!(second.track.as_ref(), Some(&cloud));
        assert_eq!(engine.previous().unwrap().track, Some(qq));
        assert_eq!(engine.next().unwrap().track, Some(cloud));
        engine.providers.set_account("netease", provider::AccountState::SignedOut);
        engine.sync_sources();
        assert!(engine.token.is_none());
        assert_eq!(engine.queue().unwrap().len(), 1);
    }

    #[test]
    fn play_favorite_uses_exact_part_and_reuses_matching_entry() {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = test_engine(dir.path()).unwrap();
        engine.audio_fixture = Some(single("https://cdn.bilivideo.com/test.m4s"));
        engine.add_favorite(&track(1)).unwrap();
        engine.add_favorite(&track(2)).unwrap();
        engine.enqueue(vec![track(1)]).unwrap();
        let (_, first) = engine.play_favorite(&track(2).key).unwrap();
        assert_eq!(cid(&first.track.unwrap()), 2);
        let (queue, again) = engine.play_favorite(&track(2).key).unwrap();
        assert_eq!(again.entry_id, first.entry_id);
        assert_eq!(queue.queue.iter().map(|item| cid(&item.track)).collect::<Vec<_>>(), vec![1, 2]);
    }

    #[test]
    fn play_all_favorites_resolves_legacy_and_commits_queue_in_order_or_not_at_all() {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = test_engine(dir.path()).unwrap();
        engine.audio_fixture = Some(single("https://cdn.bilivideo.com/test.m4s"));
        let old = engine.enqueue(vec![track(9)]).unwrap().queue[0].entry_id;
        let before = engine.play(old).unwrap();
        engine.ready(before.session).unwrap();
        engine.set_progress(before.session, 42000).unwrap();
        let saved = engine.store.restore().unwrap();
        let token = engine.token;
        engine.add_favorite(&track(0)).unwrap();
        engine.add_favorite(&Track { key: TrackKey::new(provider::ids::BILIBILI, "BV0000000001:0"), ..track(0) }).unwrap();
        engine.add_favorite(&track(2)).unwrap();
        engine.add_favorite(&track(7)).unwrap();
        engine.first_part_fixture = Some(|bvid| if bvid == BVID { Ok(1) } else { Err(Error::NoPart) });
        // Abort after rows for the old queue and earlier favorites have already been inserted.
        engine.store.conn().execute_batch("CREATE TRIGGER deny_final_favorite BEFORE INSERT ON queue_items
            WHEN NEW.track_id = (SELECT id FROM tracks WHERE provider_id = 'bilibili' AND source_id = 'BV1na4y1V7so:7')
            BEGIN SELECT RAISE(ABORT, 'deny final favorite'); END;").unwrap();
        assert!(engine.play_all_favorites().is_err());
        assert_eq!(engine.store.restore().unwrap(), saved);
        assert_eq!(engine.queue().unwrap().len(), 1);
        assert_eq!(engine.token, token);
        assert_eq!(engine.playback().unwrap().session, before.session);
        engine.store.conn().execute_batch("DROP TRIGGER deny_final_favorite;").unwrap();
        let (result, playback) = engine.play_all_favorites().unwrap();
        assert_eq!(result.queue.iter().map(|item| cid(&item.track)).collect::<Vec<_>>(), vec![9, 1, 0, 2, 7]);
        assert_eq!(playback.entry_id, Some(result.queue[1].entry_id));
        assert_eq!(cid(&playback.track.unwrap()), 1);
        let saved = engine.store.restore().unwrap();
        assert_eq!((saved.current_index, saved.progress_ms), (Some(1), 0));
        let next = engine.ended(playback.session).unwrap();
        assert_eq!(next.state, PlayState::Failed);
        assert!(!next.message.is_empty());
        assert_eq!(cid(&engine.next().unwrap().track.unwrap()), 2);
    }

    /// 队列快照永远是完整队列（不返回增量），移除当前携带 stop + clear。
    #[test]
    fn remove_current_returns_full_snapshot_with_stop() {
        let dir = std::env::temp_dir().join(format!("musea-engine-test-{}", Uuid::new_v4()));
        let mut engine = test_engine(&dir).unwrap();
        // 直接通过恢复注入两首，避免依赖网络 open
        {
            let mut s = engine.session.clone();
            s.restore(vec![track(1), track(2)], Some(0), 3, 1);
            engine.persist(&s).unwrap();
            engine.session = s;
        }
        let first = engine.queue().unwrap();
        assert_eq!(first.len(), 2);
        let snap = engine.remove(first[0].entry_id).unwrap();
        assert_eq!(snap.queue.len(), 1, "快照是完整队列，不是删除后的增量");
        assert!(snap.stop, "移除当前必须显式停播");
        assert!(snap.clear_current);
        assert!(engine.playback().unwrap().track.is_none());
        std::fs::remove_dir_all(dir).ok();
    }

    /// 重复曲目按位置恢复，且进度/音量跨实例保留。
    #[test]
    fn restore_keeps_duplicate_position_progress_and_volume() {
        let dir = std::env::temp_dir().join(format!("musea-engine-restore-{}", Uuid::new_v4()));
        {
            let mut engine = test_engine(&dir).unwrap();
            let mut s = engine.session.clone();
            s.restore(vec![track(7), track(7)], Some(1), 3, 1);
            engine.persist(&s).unwrap();
            engine.session = s;
            // 上一轮运行播放中的限频落盘：直接写入存储层
            engine.core_store().set_progress(42000).unwrap();
            engine.set_volume(0.42).unwrap();
        }
        let mut engine = test_engine(&dir).unwrap();
        engine.audio_fixture = Some(single("https://cdn.bilivideo.com/test.m4s"));
        assert_eq!(engine.queue().unwrap().len(), 2);
        let pb = engine.playback().unwrap();
        assert_eq!(pb.entry_id, Some(2), "重复曲目应恢复定位到第二条");
        assert!((engine.restored_volume().unwrap() - 0.42).abs() < 1e-6);
        // 恢复的进度进入 resume_ms，等用户显式播放当前项时在 loading 视图里带出。
        assert_eq!(engine.resume_ms, 42000);
        assert!(!engine.play(2).unwrap().source.is_empty());
        assert_eq!(engine.playback().unwrap().resume_ms, 42000, "点当前项应沿用续播位置");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn repeat_one_persists_and_restarts_at_zero() {
        let dir = tempfile::tempdir().unwrap();
        {
            let mut engine = test_engine(dir.path()).unwrap();
            let queue = engine.enqueue(vec![track(1)]).unwrap().queue;
            engine.audio_fixture = Some(single("https://cdn.bilivideo.com/test.m4s"));
            let playing = engine.play(queue[0].entry_id).unwrap();
            engine.ready(playing.session).unwrap();
            engine.set_progress(playing.session, 21000).unwrap();
            engine.set_play_order(PlayOrder::RepeatOne).unwrap();
            let repeated = engine.ended(playing.session).unwrap();
            assert_eq!(repeated.entry_id, playing.entry_id);
            assert_ne!(repeated.session, playing.session);
            assert_eq!(repeated.resume_ms, 0);
        }
        assert_eq!(test_engine(dir.path()).unwrap().play_order(), PlayOrder::RepeatOne);
    }

    #[test]
    fn switch_does_not_inherit_progress_even_when_resolve_fails_and_queue_changes() {
        for resolve_fails in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            {
                let mut engine = test_engine(dir.path()).unwrap();
                let ids = engine.session.enqueue(vec![track(1), track(2)]);
                engine.persist(&engine.session).unwrap();
                let playlist = engine.save_playlist("其他曲目").unwrap();
                let source = single("https://cdn.bilivideo.com/test.m4s");
                engine.audio_fixture = Some(source.clone());
                let first = engine.play(ids[0].entry_id).unwrap();
                engine.ready(first.session).unwrap();
                engine.set_progress(first.session, 42000).unwrap();
                engine.audio_fixture = Some(if resolve_fails { Err(Error::NoAudio) } else { source });
                let second = engine.play(ids[1].entry_id).unwrap();
                assert_eq!(second.state, if resolve_fails { PlayState::Failed } else { PlayState::Loading });
                assert_eq!(second.resume_ms, 0);
                engine.set_progress(first.session, 43000).unwrap();
                engine.load_playlist(playlist).unwrap();
                let saved = engine.core_store().restore().unwrap();
                assert_eq!((saved.current_index, saved.progress_ms), (Some(1), 0));
            }
            let engine = test_engine(dir.path()).unwrap();
            assert_eq!(cid(&engine.playback().unwrap().track.unwrap()), 2);
            assert_eq!(engine.resume_ms, 0);
        }
    }

    #[test]
    fn failed_switch_write_keeps_previous_playback_and_route() {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = test_engine(dir.path()).unwrap();
        let ids = engine.session.enqueue(vec![track(1), track(2)]);
        engine.persist(&engine.session).unwrap();
        engine.audio_fixture = Some(single("https://cdn.bilivideo.com/test.m4s"));
        let first = engine.play(ids[0].entry_id).unwrap();
        engine.core_store().set_fail_writes(true);
        assert!(engine.play(ids[1].entry_id).is_err());
        let current = engine.playback().unwrap();
        assert_eq!((current.session, current.entry_id, current.source), (first.session, first.entry_id, first.source));
    }

    /// 写库失败必须回滚内存队列：导入歌单失败后 Rust 与界面看到同一个队列。
    #[test]
    fn load_playlist_rolls_back_memory_on_write_failure() {
        let dir = std::env::temp_dir().join(format!("musea-engine-loadfail-{}", Uuid::new_v4()));
        let mut engine = test_engine(&dir).unwrap();
        {
            let mut s = engine.session.clone();
            s.restore(vec![track(1), track(2)], None, 3, 1);
            engine.persist(&s).unwrap();
            engine.session = s;
        }
        let pid = engine.save_playlist("歌单").unwrap();
        engine.core_store().set_fail_writes(true);
        assert!(engine.load_playlist(pid).is_err(), "注入的写库失败必须上抛");
        assert_eq!(engine.queue().unwrap().len(), 2, "写库失败不得污染内存队列");
        engine.core_store().set_fail_writes(false);
        engine.load_playlist(pid).unwrap();
        assert_eq!(engine.queue().unwrap().len(), 4);
        std::fs::remove_dir_all(dir).ok();
    }

    /// 写库失败必须回滚删除：队列保持原样，当前条目不受影响。
    #[test]
    fn remove_rolls_back_on_write_failure() {
        let dir = std::env::temp_dir().join(format!("musea-engine-removefail-{}", Uuid::new_v4()));
        let mut engine = test_engine(&dir).unwrap();
        {
            let mut s = engine.session.clone();
            s.restore(vec![track(1), track(2)], Some(0), 3, 1);
            engine.persist(&s).unwrap();
            engine.session = s;
        }
        let ids: Vec<u64> = engine.queue().unwrap().iter().map(|i| i.entry_id).collect();
        engine.core_store().set_fail_writes(true);
        assert!(engine.remove(ids[1]).is_err(), "注入的写库失败必须上抛");
        assert_eq!(engine.queue().unwrap().len(), 2, "写库失败不得污染内存队列");
        assert_eq!(engine.playback().unwrap().entry_id, Some(ids[0]), "失败的删除不得影响当前条目");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn deduplicating_queue_keeps_active_entry_source_and_progress() {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = test_engine(dir.path()).unwrap();
        let mut same_title = track(2);
        same_title.title = track(1).title;
        engine.session.enqueue(vec![track(1), same_title, track(1), track(3), track(3)]);
        engine.audio_fixture = Some(single("https://cdn.bilivideo.com/test.m4s"));
        let playing = engine.play(3).unwrap();
        let token = engine.token.unwrap();
        engine.ready(playing.session).unwrap();
        engine.set_progress(playing.session, 42000).unwrap();
        engine.set_play_order(PlayOrder::Shuffle).unwrap();
        assert_eq!(engine.queue_snapshot().unwrap().duplicate_count, 2);

        engine.core_store().set_fail_writes(true);
        assert!(engine.remove_duplicates().is_err());
        assert_eq!(engine.queue().unwrap().len(), 5);
        engine.core_store().set_fail_writes(false);
        let snapshot = engine.remove_duplicates().unwrap();
        assert_eq!(snapshot.queue.iter().map(|row| row.entry_id).collect::<Vec<_>>(), vec![2, 3, 4]);
        assert_eq!(snapshot.duplicate_count, 0);
        assert!(!snapshot.stop);
        let current = engine.playback().unwrap();
        assert_eq!(current.entry_id, Some(3));
        assert_eq!(current.session, playing.session);
        assert_eq!(engine.token, Some(token));
        assert_eq!(current.state, PlayState::Playing);
        assert!(snapshot.has_next && snapshot.has_previous);
        assert_eq!(engine.queue_snapshot().unwrap().queue.len(), 3);
        drop(engine);

        let restored = test_engine(dir.path()).unwrap();
        assert_eq!(restored.session.current_index(), Some(1));
        assert_eq!(restored.resume_ms, 42000);
    }

    /// 播放中途出错：自动恢复同一条目（新会话、新地址），并保住内存里最后有效的进度。
    #[test]
    fn failure_recovers_same_entry_with_new_session_and_keeps_progress() {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = test_engine(dir.path()).unwrap();
        engine.audio_fixture = Some(Ok(vec![audio(30216, &["https://cdn.bilivideo.com/a.m4s", "https://cdn.bilivideo.com/b.m4s"])]));
        let queue = engine.enqueue(vec![track(1), track(2)]).unwrap().queue;
        let first = engine.play(queue[0].entry_id).unwrap();
        engine.ready(first.session).unwrap();
        engine.set_progress(first.session, 1425000).unwrap();
        let old_token = engine.token;
        // 播放器报错时自身进度已归零；只信界面内存里的最后有效位置。错误文本含本地代理地址，不得进日志。
        let recovered = engine.report_failure(first.session, FailureKind::Resource, "Demuxing failed http://127.0.0.1:4/audio/secret", 1425000, recovery_generation()).unwrap();
        assert_eq!(recovered.state, PlayState::Loading);
        assert!(recovered.recovering);
        assert_eq!(recovered.entry_id, Some(queue[0].entry_id));
        assert_ne!(recovered.session, first.session);
        assert_eq!(recovered.resume_ms, 1425000);
        assert!(!recovered.source.is_empty());
        assert_ne!(engine.token, old_token, "恢复必须换新的音源令牌");
        assert_eq!(engine.core_store().restore().unwrap().progress_ms, 1425000);
        // 旧会话的迟到回执不影响当前会话。
        assert_eq!(engine.report_failure(first.session, FailureKind::Resource, "late", 0, recovery_generation()).unwrap().session, recovered.session);
        engine.ready(recovered.session).unwrap();
        assert_eq!(engine.playback().unwrap().state, PlayState::Playing);
        assert!(!engine.playback().unwrap().recovering);
    }

    /// 连续失败到达上限后停留失败并给出可理解的提示；手动重试开启新一轮。
    #[test]
    fn recovery_is_bounded_then_manual_retry_starts_a_new_round() {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = test_engine(dir.path()).unwrap();
        engine.audio_fixture = Some(single("https://cdn.bilivideo.com/test.m4s"));
        let queue = engine.enqueue(vec![track(1), track(2)]).unwrap().queue;
        let mut session = engine.play(queue[0].entry_id).unwrap().session;
        engine.ready(session).unwrap();
        engine.set_progress(session, 5000).unwrap();
        for attempt in 1..=2 {
            let view = engine.report_failure(session, FailureKind::Resource, "Could not open file", 5000, recovery_generation()).unwrap();
            assert!(view.recovering, "第 {attempt} 次失败应自动恢复");
            assert_eq!(view.entry_id, Some(queue[0].entry_id), "不改变播放队列与当前条目");
            assert!(view.message.is_empty(), "恢复中不展示底层错误");
            session = view.session;
            engine.ready(session).unwrap();
        }
        let stopped = engine.report_failure(session, FailureKind::Resource, "Could not open file", 5000, recovery_generation()).unwrap();
        assert_eq!(stopped.state, PlayState::Failed);
        assert_eq!(stopped.message, "音源暂不可用，请重试");
        assert_eq!((stopped.entry_id, stopped.resume_ms), (Some(queue[0].entry_id), 5000), "失败后保留进度供手动重试");
        assert!(stopped.source.is_empty());
        // 手动重试：新一轮额度，且沿用原进度。
        let manual = engine.retry().unwrap();
        assert_eq!(manual.state, PlayState::Loading);
        assert!(!manual.recovering);
        assert_eq!(manual.resume_ms, 5000);
        engine.ready(manual.session).unwrap();
        assert!(engine.report_failure(manual.session, FailureKind::Resource, "x", 5000, recovery_generation()).unwrap().recovering);
    }

    /// 明确无权限不重试；格式错误换一条音轨，不再请求同一份资源。
    #[test]
    fn access_denied_and_format_errors_avoid_pointless_retries() {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = test_engine(dir.path()).unwrap();
        engine.audio_fixture = Some(single("https://cdn.bilivideo.com/test.m4s"));
        let queue = engine.enqueue(vec![track(1)]).unwrap().queue;
        let first = engine.play(queue[0].entry_id).unwrap();
        let denied = engine.report_failure(first.session, FailureKind::AccessDenied, "Forbidden", 0, recovery_generation()).unwrap();
        assert_eq!((denied.state, denied.message), (PlayState::Failed, "当前音频暂无播放权限".to_owned()));
        assert_eq!(denied.session, first.session);

        engine.audio_fixture = Some(Ok(vec![
            audio(30280, &["https://high.bilivideo.com/a.m4s", "https://high.bilivideo.com/b.m4s"]),
            audio(30216, &["https://low.bilivideo.com/c.m4s"]),
        ]));
        let again = engine.retry().unwrap();
        assert_eq!(current_url(&engine).host_str(), Some("high.bilivideo.com"));
        let switched = engine.report_failure(again.session, FailureKind::Format, "Unsupported codec", 0, recovery_generation()).unwrap();
        assert!(switched.recovering);
        assert_eq!(current_url(&engine).host_str(), Some("low.bilivideo.com"), "格式错误应切换到其他音轨");
    }

    /// 候选顺序：同音轨剩余地址 → 其他音轨 → 刷新一次播放地址 → 次数用尽后停留失败。
    #[test]
    fn recovery_skips_failed_nodes_then_other_tracks_then_refreshes_once() {
        let cdn = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let data = crate::media::mock_cdn::sample(1024);
        let a = cdn.block_on(node(data.clone(), None, |_, _| Reply::Status(403)));
        let b = cdn.block_on(node(data.clone(), None, |_, _| Reply::Status(404)));
        // c、d 第一次正常提供数据，之后再拒绝：模拟地址随后失效。
        let c = cdn.block_on(node(data.clone(), None, |hit, _| if hit == 1 { Reply::File } else { Reply::Status(500) }));
        let d = cdn.block_on(node(data.clone(), None, |hit, _| if hit == 1 { Reply::File } else { Reply::Status(403) }));
        let dir = tempfile::tempdir().unwrap();
        let mut engine = test_engine(dir.path()).unwrap();
        engine.audio_fixture = Some(Ok(vec![
            audio(1, &[a.url().as_str(), b.url().as_str()]),
            audio(2, &[c.url().as_str()]),
        ]));
        engine.refresh_fixture = Some(Ok(vec![audio(9, &[d.url().as_str()])]));
        let queue = engine.enqueue(vec![track(1)]).unwrap().queue;
        let first = engine.play(queue[0].entry_id).unwrap();
        // 首次打开：代理已把同一音轨的两个节点都试过，都返回错误状态。
        assert!(fetch_source(&mut engine).is_err());
        assert_eq!((a.hit_count(), b.hit_count(), c.hit_count()), (1, 1, 0));
        let recovered = engine.report_failure(first.session, FailureKind::Resource, "Could not open file", 0, recovery_generation()).unwrap();
        assert!(recovered.recovering);
        assert_eq!((engine.audio_index, current_url(&engine)), (1, c.url()), "失败的地址不再使用，改用其他音轨");
        assert_eq!(c.hit_count(), 0, "恢复只登记地址，不做预测速请求");
        assert_eq!(engine.recovery.refreshes, 0, "缓存里还有可用候选时不刷新");
        engine.ready(recovered.session).unwrap();
        assert_eq!(fetch_source(&mut engine).unwrap(), data);

        // 缓存候选全部失败后刷新一次播放地址，改用接口新返回的地址，并保住进度。
        engine.set_progress(recovered.session, 42000).unwrap();
        assert!(fetch_source(&mut engine).is_err());
        let refreshed = engine.report_failure(recovered.session, FailureKind::Resource, "Could not open file", 42000, recovery_generation()).unwrap();
        assert!(refreshed.recovering);
        assert_eq!((engine.audio_index, current_url(&engine), engine.recovery.refreshes), (0, d.url(), 1));
        assert_eq!(refreshed.resume_ms, 42000);
        engine.ready(refreshed.session).unwrap();
        assert_eq!(fetch_source(&mut engine).unwrap(), data);

        // 恢复次数用尽：直接停留失败，不无限重试。
        assert!(fetch_source(&mut engine).is_err());
        let stopped = engine.report_failure(refreshed.session, FailureKind::Resource, "Could not open file", 42000, recovery_generation()).unwrap();
        assert_eq!((stopped.state, stopped.message), (PlayState::Failed, "音源暂不可用，请重试".to_owned()));
        assert_eq!((engine.recovery.attempts, engine.recovery.refreshes), (2, 1));
        assert_eq!(stopped.resume_ms, 42000, "失败后保留进度供手动重试");
    }

    /// 传输中途断流是瞬时故障：直接复用缓存里的地址重新加载，不刷新、不记为失败节点。
    #[test]
    fn transient_interruption_reuses_cached_candidates_without_refresh() {
        let cdn = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let data = crate::media::mock_cdn::sample(1024);
        // 每次响应都只发一半：代理续传两次后放弃，但节点并未返回错误状态。
        let a = cdn.block_on(node(data.clone(), None, |_, _| Reply::Truncate(100)));
        let dir = tempfile::tempdir().unwrap();
        let mut engine = test_engine(dir.path()).unwrap();
        engine.audio_fixture = Some(single(a.url().as_str()));
        let queue = engine.enqueue(vec![track(1)]).unwrap().queue;
        let first = engine.play(queue[0].entry_id).unwrap();
        engine.ready(first.session).unwrap();
        engine.set_progress(first.session, 90000).unwrap();
        assert!(fetch_source(&mut engine).is_err());
        assert!(engine.media.outcome(&engine.token.unwrap()).unwrap().interrupted.is_some());
        let recovered = engine.report_failure(first.session, FailureKind::Interrupted, "stream interrupted", 90000, recovery_generation()).unwrap();
        assert!(recovered.recovering);
        assert_eq!(current_url(&engine), a.url());
        assert_eq!((engine.recovery.refreshes, recovered.resume_ms), (0, 90000));
    }

    /// 缓存候选全部失败、刷新播放地址本身也失败：按网络异常提示，不做更多重试。
    #[test]
    fn refresh_failure_reports_network_problem_without_retrying() {
        let cdn = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let a = cdn.block_on(node(Vec::new(), None, |_, _| Reply::Status(403)));
        let dir = tempfile::tempdir().unwrap();
        let mut engine = test_engine(dir.path()).unwrap();
        engine.audio_fixture = Some(single(a.url().as_str()));
        engine.refresh_fixture = Some(Err(Error::Network("timeout".into())));
        let queue = engine.enqueue(vec![track(1)]).unwrap().queue;
        let first = engine.play(queue[0].entry_id).unwrap();
        assert!(fetch_source(&mut engine).is_err());
        let stopped = engine.report_failure(first.session, FailureKind::Network, "Network error", 0, recovery_generation()).unwrap();
        assert_eq!(stopped.state, PlayState::Failed);
        assert_eq!(stopped.message, "网络异常，点击播放重试");
        assert_eq!((engine.recovery.attempts, engine.recovery.refreshes), (0, 1));
    }

    /// 代理确认断流而播放器按「播完」处理：不能切到下一首，按断点恢复。
    #[test]
    fn interrupted_stream_reported_as_ended_recovers_instead_of_advancing() {
        let cdn = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let data = crate::media::mock_cdn::sample(1024);
        // 奇数次命中发一半就断开，偶数次命中拒绝续传：数据流每次都会异常终止。
        let a = cdn.block_on(node(data.clone(), None, |hit, _| if hit % 2 == 1 { Reply::Truncate(100) } else { Reply::Status(500) }));
        let dir = tempfile::tempdir().unwrap();
        let mut engine = test_engine(dir.path()).unwrap();
        engine.audio_fixture = Some(single(a.url().as_str()));
        // 节点先断流又拒绝续传，会被记为失败地址；刷新后接口返回同一节点上重新签名的地址，才重新尝试。
        let resigned = format!("{}?deadline=2", a.url());
        engine.refresh_fixture = Some(single(&resigned));
        let queue = engine.enqueue(vec![track(1), track(2)]).unwrap().queue;
        let first = engine.play(queue[0].entry_id).unwrap();
        engine.ready(first.session).unwrap();
        engine.set_progress(first.session, 1425000).unwrap();
        assert!(fetch_source(&mut engine).is_err());
        let recovered = engine.ended_at(first.session, 1425000, 3600000, recovery_generation()).unwrap();
        assert_eq!(engine.recovery.refreshes, 1);
        assert!(recovered.recovering, "断流不等于播完");
        assert_eq!((recovered.entry_id, recovered.resume_ms), (Some(queue[0].entry_id), 1425000));
        assert_eq!(current_url(&engine).as_str(), resigned);
        // 恢复后的新令牌再次断流，但播放位置已在末尾附近：按自然结束推进。
        engine.ready(recovered.session).unwrap();
        assert!(fetch_source(&mut engine).is_err());
        let next = engine.ended_at(recovered.session, 3599500, 3600000, recovery_generation()).unwrap();
        assert_eq!(next.state, PlayState::Loading);
        assert_eq!((next.entry_id, next.resume_ms), (Some(queue[1].entry_id), 0));
        assert!(!next.recovering);
        // 没有断流记录的播完照常推进。
        engine.ready(next.session).unwrap();
        let last = engine.ended_at(next.session, 120000, 120000, recovery_generation()).unwrap();
        assert_eq!(last.state, PlayState::Idle, "队尾播完停止，不循环");
    }

    /// 恢复期间用户切歌：迟到的恢复结果与旧会话回执全部丢弃，只播新歌曲。
    #[test]
    fn switching_songs_during_recovery_discards_late_results() {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = test_engine(dir.path()).unwrap();
        engine.audio_fixture = Some(single("https://cdn.bilivideo.com/test.m4s"));
        let queue = engine.enqueue(vec![track(1), track(2)]).unwrap().queue;
        let first = engine.play(queue[0].entry_id).unwrap();
        let recovering = engine.report_failure(first.session, FailureKind::Resource, "x", 30000, recovery_generation()).unwrap();
        assert!(recovering.recovering);
        let second = engine.next().unwrap();
        assert_eq!(second.entry_id, Some(queue[1].entry_id));
        assert!(!second.recovering);
        assert_eq!(engine.resume_ms, 0, "切歌不继承上一首的恢复进度");
        engine.report_failure(recovering.session, FailureKind::Resource, "late", 30000, recovery_generation()).unwrap();
        engine.ready(recovering.session).unwrap();
        engine.ended_at(recovering.session, 1000, 1000, recovery_generation()).unwrap();
        let current = engine.playback().unwrap();
        assert_eq!((current.session, current.entry_id, current.state), (second.session, second.entry_id, PlayState::Loading));
    }

    /// 正常播放持续推进达到阈值后才重置恢复额度；暂停（进度不动）不累计。
    #[test]
    fn healthy_playback_resets_recovery_budget() {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = test_engine(dir.path()).unwrap();
        engine.healthy_reset_after = Some(Duration::from_secs(3600));
        engine.audio_fixture = Some(single("https://cdn.bilivideo.com/test.m4s"));
        let queue = engine.enqueue(vec![track(1)]).unwrap().queue;
        let first = engine.play(queue[0].entry_id).unwrap();
        engine.ready(first.session).unwrap();
        let recovered = engine.report_failure(first.session, FailureKind::Resource, "x", 1000, recovery_generation()).unwrap();
        assert_eq!(engine.recovery.attempts, 1);
        engine.ready(recovered.session).unwrap();
        engine.set_progress(recovered.session, 2000).unwrap();
        engine.set_progress(recovered.session, 2000).unwrap();
        assert_eq!(engine.recovery.healthy, Duration::ZERO, "进度没有推进不算健康播放");
        engine.set_progress(recovered.session, 7000).unwrap();
        assert_eq!(engine.recovery.attempts, 1, "未达到阈值前不清零");
        engine.healthy_reset_after = Some(Duration::ZERO);
        engine.set_progress(recovered.session, 12000).unwrap();
        assert_eq!(engine.recovery.attempts, 0, "持续推进后重新获得完整额度");
        assert!(engine.report_failure(recovered.session, FailureKind::Resource, "x", 12000, recovery_generation()).unwrap().recovering);
    }

    #[test]
    fn removing_current_entry_during_recovery_stops_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = test_engine(dir.path()).unwrap();
        engine.audio_fixture = Some(single("https://cdn.bilivideo.com/test.m4s"));
        let queue = engine.enqueue(vec![track(1), track(2)]).unwrap().queue;
        let first = engine.play(queue[0].entry_id).unwrap();
        let recovering = engine.report_failure(first.session, FailureKind::Resource, "x", 0, recovery_generation()).unwrap();
        assert!(recovering.recovering);
        let snapshot = engine.remove(queue[0].entry_id).unwrap();
        assert!(snapshot.stop && snapshot.clear_current);
        assert!(engine.audio_plan.is_empty());
        assert_eq!(engine.playback().unwrap().state, PlayState::Idle);
        assert_eq!(engine.recovery.attempts, 0);
    }

    /// 恢复加载停在断点即告完成：用户保持暂停时不再计时，之后的暂停时长不占恢复预算。
    #[test]
    fn recovery_settles_when_ready_even_if_the_user_stays_paused() {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = test_engine(dir.path()).unwrap();
        engine.audio_fixture = Some(single("https://cdn.bilivideo.com/test.m4s"));
        let queue = engine.enqueue(vec![track(1)]).unwrap().queue;
        let first = engine.play(queue[0].entry_id).unwrap();
        engine.ready(first.session).unwrap();
        engine.set_progress(first.session, 8000).unwrap();
        let recovered = engine.report_failure(first.session, FailureKind::Resource, "x", 8000, recovery_generation()).unwrap();
        assert!(engine.recovery.started.is_some());
        // 播放器在断点就绪，用户选择保持暂停：界面此时上报的是暂停。
        let paused = engine.pause(recovered.session, true).unwrap();
        assert_eq!(paused.state, PlayState::Paused);
        assert_eq!(engine.resume_ms, 8000, "断点在恢复期间保持不变");
        assert!(engine.recovery.started.is_none(), "断点就绪即结算");
        let spent = engine.recovery.spent;
        assert!(spent < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(120));
        let playing = engine.pause(recovered.session, false).unwrap();
        assert_eq!(playing.state, PlayState::Playing);
        assert_eq!(engine.recovery.spent, spent, "用户暂停的时长不计入恢复预算");
    }

    /// 新断点要跨恢复会话保留，失败后的普通采样不能覆盖它。
    #[test]
    fn recovery_seek_survives_another_load_failure_but_stale_samples_do_not() {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = test_engine(dir.path()).unwrap();
        engine.audio_fixture = Some(single("https://cdn.bilivideo.com/test.m4s"));
        let entry = engine.enqueue(vec![track(1)]).unwrap().queue[0].entry_id;
        let first = engine.play(entry).unwrap();
        engine.ready(first.session).unwrap();
        let recover = |engine: &mut Engine, session, ms| {
            engine.report_failure(session, FailureKind::Resource, "test", ms, recovery_generation()).unwrap()
        };
        let retry = recover(&mut engine, first.session, 8000);
        let next = recover(&mut engine, retry.session, 12000);
        assert_eq!(next.resume_ms, 12000);
        let failed = recover(&mut engine, next.session, 16000);
        assert_eq!(failed.state, PlayState::Failed);
        engine.set_progress(failed.session, 0).unwrap();
        assert_eq!(engine.retry().unwrap().resume_ms, 16000);
    }

    #[test]
    fn zero_position_is_a_valid_resume_point() {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = test_engine(dir.path()).unwrap();
        engine.audio_fixture = Some(single("https://cdn.bilivideo.com/test.m4s"));
        let queue = engine.enqueue(vec![track(1)]).unwrap().queue;
        let first = engine.play(queue[0].entry_id).unwrap();
        engine.ready(first.session).unwrap();
        // 节流窗口里最后一次落盘的位置；之后用户拖回开头，还没来得及再次落盘。
        engine.set_progress(first.session, 25000).unwrap();
        let recovered = engine.report_failure(first.session, FailureKind::Resource, "x", 0, recovery_generation()).unwrap();
        assert_eq!(recovered.resume_ms, 0);
        assert_eq!(engine.store.restore().unwrap().progress_ms, 0);
    }

    /// 一轮内的健康播放必须连续：两次恢复之间的播放时长不能与之后的相加。
    #[test]
    fn healthy_playback_must_be_continuous_across_recoveries() {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = test_engine(dir.path()).unwrap();
        engine.healthy_reset_after = Some(Duration::from_secs(10));
        engine.audio_fixture = Some(single("https://cdn.bilivideo.com/test.m4s"));
        let queue = engine.enqueue(vec![track(1)]).unwrap().queue;
        let mut session = engine.play(queue[0].entry_id).unwrap().session;
        engine.ready(session).unwrap();
        // 按不超过 6 秒的间隔模拟一段正常推进的播放（更长的间隔会被当作中间暂停过）。
        let advance = |engine: &mut Engine, session: u64, from: u64, healthy_for: Duration| {
            let mut position = from;
            let mut left = healthy_for;
            engine.set_progress(session, position).unwrap();
            while !left.is_zero() {
                let step = left.min(Duration::from_secs(4));
                engine.recovery.last_report = Some((Instant::now() - step, position));
                position += 1000;
                engine.set_progress(session, position).unwrap();
                left = left.saturating_sub(step);
            }
        };
        let recovered = engine.report_failure(session, FailureKind::Resource, "x", 1000, recovery_generation()).unwrap();
        assert_eq!(engine.recovery.attempts, 1);
        session = recovered.session;
        engine.ready(session).unwrap();
        advance(&mut engine, session, 2000, Duration::from_secs(8));
        assert!((Duration::from_secs(8)..Duration::from_secs(9)).contains(&engine.recovery.healthy), "{:?}", engine.recovery.healthy);
        // 中间出现一次新的故障：健康时长从零开始，不能与故障前的 8 秒相加凑满阈值。
        let again = engine.report_failure(session, FailureKind::Resource, "x", 3000, recovery_generation()).unwrap();
        assert_eq!(engine.recovery.attempts, 2);
        session = again.session;
        engine.ready(session).unwrap();
        advance(&mut engine, session, 4000, Duration::from_secs(2));
        assert_eq!(engine.recovery.attempts, 2, "断断续续的播放不恢复额度");
        advance(&mut engine, session, 5000, Duration::from_secs(8));
        assert_eq!(engine.recovery.attempts, 0, "恢复后连续正常推进达到阈值才重新获得额度");
    }

    #[test]
    fn loading_time_includes_concurrent_proxy_wait() {
        let mut recovery = Recovery { started: Some(Instant::now() - Duration::from_secs(8)), ..Default::default() };
        recovery.charge_failure(Duration::from_secs(7));
        assert!((8..10).contains(&recovery.spent.as_secs()));
        recovery.charge_failure(Duration::from_secs(2));
        assert!((10..12).contains(&recovery.spent.as_secs()));
    }

    /// 代理层花在换节点与续传上的时间计入恢复预算；恢复加载期间的等待已由加载计时覆盖，不重复计算。
    #[test]
    fn proxy_recovery_effort_counts_toward_the_budget() {
        let cdn = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let data = crate::media::mock_cdn::sample(1024);
        // b 第一次正常，之后一律拒绝：就绪后的请求在两个节点上都失败。
        let b = cdn.block_on(node(data, None, |hit, _| if hit == 1 { Reply::File } else { Reply::Status(500) }));
        let dir = tempfile::tempdir().unwrap();
        let mut engine = test_engine(dir.path()).unwrap();
        engine.audio_fixture = Some(Ok(vec![audio(1, &[closed_port().as_str(), b.url().as_str()])]));
        let queue = engine.enqueue(vec![track(1)]).unwrap().queue;
        let mut session = engine.play(queue[0].entry_id).unwrap().session;
        // 首次打开：第一个地址连不上，换到 b 才拿到数据。健康播放后旧的代理耗时应清零。
        assert!(fetch_source(&mut engine).is_ok());
        engine.ready(session).unwrap();
        let counted = engine.media.outcome(&engine.token.unwrap()).unwrap().recovery_spent;
        assert!(counted > Duration::ZERO);
        engine.healthy_reset_after = Some(Duration::ZERO);
        engine.set_progress(session, 500).unwrap();
        engine.set_progress(session, 1000).unwrap();
        engine.healthy_reset_after = None;
        session = engine.report_failure(session, FailureKind::Resource, "x", 1000, recovery_generation()).unwrap().session;
        assert_eq!(engine.recovery.spent, Duration::ZERO);
        engine.ready(session).unwrap();
        // 就绪之后代理层又在两个节点上都碰了壁才放弃：这部分计入预算。
        assert!(fetch_source(&mut engine).is_err());
        let effort = engine.token.and_then(|token| engine.media.outcome(&token)).unwrap().recovery_spent;
        assert!(effort > Duration::ZERO);
        engine.report_failure(session, FailureKind::Resource, "x", 2000, recovery_generation()).unwrap();
        assert!(engine.recovery.spent >= effort, "就绪后代理换节点的等待计入预算：{:?} < {effort:?}", engine.recovery.spent);
    }

    /// 出错之后用户已经切歌或重试：自动恢复让位，旧地址失效，由排在其后的用户操作接管。
    #[test]
    fn user_action_after_failure_skips_auto_recovery() {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = test_engine(dir.path()).unwrap();
        engine.audio_fixture = Some(single("https://cdn.bilivideo.com/test.m4s"));
        let queue = engine.enqueue(vec![track(1)]).unwrap().queue;
        let first = engine.play(queue[0].entry_id).unwrap();
        engine.ready(first.session).unwrap();
        // 模拟上一代回执，不改变其他并行测试使用的取消代次。
        let generation = recovery_generation().wrapping_sub(1);
        let view = engine.report_failure(first.session, FailureKind::Resource, "x", 1000, generation).unwrap();
        assert_eq!(view.state, PlayState::Failed);
        assert!(!view.recovering);
        assert_eq!(engine.recovery.attempts, 0);
        assert!(engine.token.is_none(), "停留失败时旧地址立即失效");
        assert_eq!(engine.resume_ms, 1000, "进度保留给手动重试");
    }

    /// 等待网络请求时用户操作：立即返回，不等请求超时。
    #[test]
    fn cancellable_wait_returns_promptly_when_the_user_acts() {
        let dir = tempfile::tempdir().unwrap();
        let engine = test_engine(dir.path()).unwrap();
        let counter = std::sync::Arc::new(AtomicU64::new(0));
        let cancel = counter.clone();
        let request = async move {
            tokio::time::sleep(Duration::from_millis(75)).await;
            cancel.fetch_add(1, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_secs(30)).await;
        };
        let started = Instant::now();
        let result = engine.await_cancellable(&counter, 0, request);
        assert!(matches!(result, Err(Error::Network(_))));
        assert!(started.elapsed() < Duration::from_secs(5), "取消后代次轮询应在一两个间隔内返回");
        // 没有用户操作时正常等到请求结束。
        assert_eq!(engine.await_cancellable(&counter, 1, async { tokio::time::sleep(Duration::from_millis(20)).await }), Ok(()));
    }

    /// 刷新播放地址返回与本轮已确认失败完全相同的地址：不重复尝试，直接停留失败。
    #[test]
    fn identical_failed_addresses_are_not_retried_after_refresh() {
        let cdn = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let data = crate::media::mock_cdn::sample(1024);
        let a = cdn.block_on(node(data, None, |hit, _| if hit % 2 == 1 { Reply::Truncate(100) } else { Reply::Status(500) }));
        let dir = tempfile::tempdir().unwrap();
        let mut engine = test_engine(dir.path()).unwrap();
        engine.audio_fixture = Some(single(a.url().as_str()));
        engine.refresh_fixture = Some(single(a.url().as_str()));
        let queue = engine.enqueue(vec![track(1)]).unwrap().queue;
        let first = engine.play(queue[0].entry_id).unwrap();
        engine.ready(first.session).unwrap();
        engine.set_progress(first.session, 1425000).unwrap();
        assert!(fetch_source(&mut engine).is_err());
        let stopped = engine.ended_at(first.session, 1425000, 3600000, recovery_generation()).unwrap();
        assert_eq!(stopped.state, PlayState::Failed);
        assert_eq!(stopped.message, "网络异常，点击播放重试");
        assert_eq!(engine.recovery.refreshes, 1, "刷新机会照常消耗");
        assert_eq!(a.hit_count(), 2, "刷新后没有再访问相同地址");
    }

    /// 刷新播放地址本身失败时保留真实原因：权限问题不能说成网络异常。
    #[test]
    fn refresh_failure_keeps_its_real_reason() {
        let cdn = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let a = cdn.block_on(node(Vec::new(), None, |_, _| Reply::Status(403)));
        let dir = tempfile::tempdir().unwrap();
        let mut engine = test_engine(dir.path()).unwrap();
        engine.audio_fixture = Some(single(a.url().as_str()));
        let queue = engine.enqueue(vec![track(1)]).unwrap().queue;
        let mut session = engine.play(queue[0].entry_id).unwrap().session;
        engine.ready(session).unwrap();
        for (error, message) in [
            (Error::Platform(-403, "访问权限不足".into()), "当前音频暂无播放权限"),
            (Error::Network("timeout".into()), "网络异常，点击播放重试"),
            (Error::NoAudio, "音源暂不可用，请重试"),
        ] {
            engine.refresh_fixture = Some(Err(error));
            // 代理先确认这个地址不可用，恢复才会去刷新播放地址。
            assert!(fetch_source(&mut engine).is_err());
            let stopped = engine.report_failure(session, FailureKind::Resource, "x", 0, recovery_generation()).unwrap();
            assert_eq!((stopped.state, stopped.message.as_str()), (PlayState::Failed, message));
            session = engine.retry().unwrap().session;
            engine.ready(session).unwrap();
        }
    }

    #[test]
    fn error_text_is_sanitized_before_logging() {
        assert_eq!(sanitize_reason("Demuxing failed http://127.0.0.1:4/audio/secret-token"), "Demuxing failed [url]");
        assert_eq!(sanitize_reason("Could not open file"), "Could not open file");
        assert_eq!(sanitize_reason(&"x".repeat(500)).len(), 200);
    }
}
