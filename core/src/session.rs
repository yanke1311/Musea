//! 播放会话与队列：Rust 是唯一的推进者。
//! 三种身份严格分离：
//!   - 曲目      = TrackKey（来源插件 + 该平台的资源 ID）
//!   - 队列条目  = entry_id（一次入队）
//!   - 播放会话  = session_id（一次切歌）
//!
//! 回执必须携带 session_id；旧会话的结果不能推进当前队列。

use crate::error::Error;
use std::collections::HashSet;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum PlayOrder {
    #[default]
    Sequential,
    RepeatAll,
    RepeatOne,
    Shuffle,
}

impl PlayOrder {
    pub fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::Sequential),
            1 => Some(Self::RepeatAll),
            2 => Some(Self::RepeatOne),
            3 => Some(Self::Shuffle),
            _ => None,
        }
    }
}

/// 歌曲唯一身份：来源插件 ID + 该平台内不透明的资源 ID。
/// `source_id` 只由对应插件解释（B 站为 `BV 号:CID`），Core 不拆分、不推断。
/// 统一用字符串：兼容数字/组合标识，也避开 QML 与 JS 的大整数精度问题。
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TrackKey {
    pub provider: String,
    pub source_id: String,
}

impl TrackKey {
    pub fn new(provider: &str, source_id: impl Into<String>) -> Self {
        Self { provider: provider.to_owned(), source_id: source_id.into() }
    }

    pub fn parse(value: &str) -> Option<Self> {
        let (provider, source_id) = value.split_once(':')?;
        (crate::provider::is_builtin(provider) && !source_id.is_empty()).then(|| Self { provider: provider.to_owned(), source_id: source_id.to_owned() })
    }
}

/// 统一歌曲模型。平台特有字段留在各插件内部；这里只有跨平台稳定的展示字段。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    pub key: TrackKey,
    pub title: String,
    /// 适合展示的创作者名称（B 站为 UP 主，音乐平台为歌手）。
    pub artist: String,
    pub cover: String,
    /// 所属合集：音乐平台为专辑，B 站多分 P 视频为视频标题；没有时为空。
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
}

/// 跨端传递用的单一字符串：`provider:source_id`（按第一个冒号拆分）。
impl std::fmt::Display for TrackKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.provider, self.source_id)
    }
}

impl Track {
    /// 歌曲卡片上的展示行：歌手与合集，缺哪个省哪个。
    pub fn detail_line(&self) -> String {
        match (&self.album, self.artist.is_empty()) {
            (Some(album), true) => album.clone(),
            (Some(album), false) if album != &self.title => format!("{} · {}", self.artist, album),
            (_, false) => self.artist.clone(),
            (_, true) => String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueItem {
    pub entry_id: u64,
    pub track: Track,
}

/// 当前播放状态。playing/paused 由 Qt 回报；loading 表示已切歌、等待 Ready。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlayState {
    #[default]
    Idle,
    Loading,
    Playing,
    Paused,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Playback {
    pub state: PlayState,
    pub session: u64,
    pub entry_id: Option<u64>,
    pub track: Option<Track>,
    pub message: String,
}

/// Rust 决定推进时产生的意图，由上层解析音源后交给 Qt 播放。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    /// 开始播放某个条目（新会话已分配）。
    Start { session: u64, entry_id: u64, track: Track, resume: bool },
    /// 停止当前播放（移除当前条目 / 队尾停止）。保留 current 以便界面显示当前曲目。
    Stop { session: u64, clear_current: bool },
    /// 无需动作（过期回执、无条目等）。
    None,
}

#[derive(Debug, Clone, Default)]
pub struct Session {
    // 仅影响可见队列与导航；持久化仍使用完整队列，退出账号不会改变原索引。
    sources: Option<Arc<HashSet<String>>>,
    queue: Arc<Vec<QueueItem>>,
    play_order: PlayOrder,
    shuffled_ids: Arc<Vec<u64>>,
    next_entry: u64,
    next_session: u64,
    current: Option<u64>,
    state: PlayState,
    session: u64,
    message: String,
}

impl Session {
    pub fn new() -> Self { Self { next_entry: 1, next_session: 1, ..Self::default() } }

    /// 从本地快照重建队列。恢复后保持 Idle：不自动出声，等用户显式播放。
    pub fn restore(&mut self, tracks: Vec<Track>, current_index: Option<usize>, next_entry: u64, next_session: u64) {
        let first = self.next_entry;
        self.next_entry += tracks.len() as u64;
        self.queue = Arc::new(tracks.into_iter().enumerate().map(|(index, track)| QueueItem {
            entry_id: first + index as u64,
            track,
        }).collect());
        self.next_entry = self.next_entry.max(next_entry);
        self.next_session = self.next_session.max(next_session.max(1));
        self.current = current_index.and_then(|i| self.queue.get(i)).map(|e| e.entry_id);
        self.state = PlayState::Idle;
        self.session = 0;
        self.message.clear();
        self.set_play_order(self.play_order);
    }

    pub(crate) fn set_sources(&mut self, sources: HashSet<String>) {
        self.sources = Some(Arc::new(sources));
    }

    pub(crate) fn visible(&self, track: &Track) -> bool {
        self.sources.as_ref().is_none_or(|ids| ids.contains(&track.key.provider))
    }

    pub(crate) fn visible_queue(&self) -> impl Iterator<Item = &QueueItem> {
        self.queue.iter().filter(|item| self.visible(&item.track))
    }

    pub(crate) fn suspend(&mut self) { self.stop(false); }

    pub fn queue(&self) -> &[QueueItem] { &self.queue }
    pub(crate) fn replace_track(&mut self, entry_id: u64, track: Track) {
        if let Some(item) = Arc::make_mut(&mut self.queue).iter_mut().find(|item| item.entry_id == entry_id) {
            item.track = track;
        }
    }

    pub fn current_entry(&self) -> Option<u64> { self.current }
    pub fn play_order(&self) -> PlayOrder { self.play_order }
    pub fn set_play_order(&mut self, order: PlayOrder) {
        self.play_order = order;
        let mut ids = Vec::new();
        if order == PlayOrder::Shuffle {
            ids.extend(self.queue.iter().map(|item| item.entry_id));
            ids.sort_by_cached_key(|_| Uuid::new_v4());
        }
        self.shuffled_ids = Arc::new(ids);
    }
    pub fn next_entry_id(&self) -> u64 { self.next_entry }
    pub fn next_session_id(&self) -> u64 { self.next_session }
    pub fn current_index(&self) -> Option<usize> {
        let id = self.current?;
        self.queue.iter().position(|e| e.entry_id == id)
    }
    pub fn playback(&self) -> Playback {
        let track = self.current
            .and_then(|id| self.queue.iter().find(|e| e.entry_id == id))
            .map(|e| e.track.clone());
        Playback {
            state: self.state,
            session: self.session,
            entry_id: self.current,
            track,
            message: self.message.clone(),
        }
    }

    pub(crate) fn is_current(&self, session: u64) -> bool {
        session != 0 && self.current.is_some() && self.session == session
    }

    pub fn accepts_progress(&self, session: u64) -> bool {
        self.is_current(session) && matches!(self.state, PlayState::Playing | PlayState::Paused)
    }

    /// 入队：不改变播放状态。同一曲目重新入队会获得新的 entry_id。
    pub fn enqueue(&mut self, tracks: Vec<Track>) -> Vec<QueueItem> {
        let mut added = Vec::with_capacity(tracks.len());
        let queue = Arc::make_mut(&mut self.queue);
        for track in tracks {
            let item = QueueItem { entry_id: self.next_entry, track };
            self.next_entry += 1;
            queue.push(item.clone());
            added.push(item);
        }
        if self.play_order == PlayOrder::Shuffle {
            let mut ids: Vec<_> = added.iter().map(|item| item.entry_id).collect();
            ids.sort_by_cached_key(|_| Uuid::new_v4());
            Arc::make_mut(&mut self.shuffled_ids).extend(ids);
        }
        added
    }

    /// 开始播放指定条目：分配新会话，旧会话自动失效。
    pub fn play_entry(&mut self, entry_id: u64) -> Result<Intent, Error> {
        if !self.visible_queue().any(|e| e.entry_id == entry_id) {
            return Err(Error::Internal("条目不存在".into()));
        }
        Ok(self.begin(entry_id, true))
    }

    fn begin(&mut self, entry_id: u64, resume: bool) -> Intent {
        self.session = self.next_session;
        self.next_session += 1;
        self.current = Some(entry_id);
        self.state = PlayState::Loading;
        self.message.clear();
        let track = self.queue.iter().find(|e| e.entry_id == entry_id).unwrap().track.clone();
        Intent::Start { session: self.session, entry_id, track, resume }
    }

    /// 重试当前条目：分配新会话以丢弃旧回执。
    pub fn retry(&mut self) -> Intent {
        match self.current {
            Some(id) => self.begin(id, true),
            None => Intent::None,
        }
    }

    pub(crate) fn neighbor(&self, delta: isize, allowed: impl Fn(&TrackKey) -> bool) -> Option<u64> {
        let len = self.queue.len();
        if len < 2 { return None; }
        let shuffled = self.play_order == PlayOrder::Shuffle;
        let index = if shuffled {
            let id = self.current?;
            self.shuffled_ids.iter().position(|entry| *entry == id)?
        } else {
            self.current_index()?
        };
        let wrap = shuffled || self.play_order == PlayOrder::RepeatAll;
        let mut at = index;
        for _ in 1..len {
            at = match at.checked_add_signed(delta).filter(|i| *i < len) {
                Some(i) => i,
                None if wrap => if delta < 0 { len - 1 } else { 0 },
                None => return None,
            };
            let row = if shuffled {
                let id = self.shuffled_ids.get(at)?;
                self.queue.iter().find(|row| row.entry_id == *id)?
            } else { &self.queue[at] };
            if self.visible(&row.track) && allowed(&row.track.key) { return Some(row.entry_id); }
        }
        None
    }

    pub fn has_next(&self) -> bool { self.neighbor(1, |_| true).is_some() }
    pub fn has_previous(&self) -> bool { self.neighbor(-1, |_| true).is_some() }

    /// 手动切歌：旧会话失效。边界返回无操作（界面按 has_next/has_previous 禁用按钮；
    /// 即使导航标志陈旧导致误点，也不得把正在播放的曲目停掉）。
    pub fn next(&mut self) -> Intent { self.navigate(1, |_| true) }
    pub fn previous(&mut self) -> Intent { self.navigate(-1, |_| true) }

    pub(crate) fn navigate(&mut self, delta: isize, allowed: impl Fn(&TrackKey) -> bool) -> Intent {
        match self.neighbor(delta, allowed) {
            Some(id) => self.begin(id, false),
            None => Intent::None,
        }
    }

    fn stop(&mut self, clear_current: bool) -> Intent {
        let session = self.session;
        self.session = 0;
        self.state = PlayState::Idle;
        self.message.clear();
        if clear_current {
            self.current = None;
        }
        Intent::Stop { session, clear_current }
    }

    /// 移除条目：若移除的是当前条目则停播并清除当前项。
    pub fn remove(&mut self, entry_id: u64) -> (bool, Intent) {
        let Some(index) = self.queue.iter().position(|e| e.entry_id == entry_id) else {
            return (false, Intent::None);
        };
        Arc::make_mut(&mut self.queue).remove(index);
        if self.play_order == PlayOrder::Shuffle {
            Arc::make_mut(&mut self.shuffled_ids).retain(|id| *id != entry_id);
        }
        if self.current == Some(entry_id) {
            (true, self.stop(true))
        } else {
            (true, Intent::None)
        }
    }

    /// 与当前曲目资源相同的其他条目。严格按来源资源 ID 去重：不同平台同名歌曲不是同一资源。
    pub fn duplicate_entries(&self) -> HashSet<u64> {
        let mut seen = HashSet::new();
        if let Some(index) = self.current_index() {
            seen.insert(self.queue[index].track.key.clone());
        }
        self.visible_queue().filter_map(|item| {
            (self.current != Some(item.entry_id) && !seen.insert(item.track.key.clone()))
                .then_some(item.entry_id)
        }).collect()
    }

    pub fn remove_duplicates(&mut self) -> bool {
        let duplicates = self.duplicate_entries();
        if duplicates.is_empty() { return false; }
        Arc::make_mut(&mut self.queue).retain(|item| !duplicates.contains(&item.entry_id));
        Arc::make_mut(&mut self.shuffled_ids).retain(|id| !duplicates.contains(id));
        true
    }

    /// Qt 报告播放就绪。只接受当前会话。
    pub fn on_ready(&mut self, session: u64) -> Playback {
        if self.is_current(session) && self.state == PlayState::Loading {
            self.state = PlayState::Playing;
        }
        self.playback()
    }

    /// Qt 报告失败：停留在当前条目，支持重试或手动跳过，不做全队列循环。
    pub fn on_failed(&mut self, session: u64, reason: &str) -> Playback {
        if self.is_current(session) && self.state != PlayState::Idle && self.state != PlayState::Failed {
            self.state = PlayState::Failed;
            self.message = reason.to_owned();
        }
        self.playback()
    }

    /// Qt 报告暂停/恢复（不推进队列）。
    pub fn on_pause(&mut self, session: u64, paused: bool) -> Playback {
        if self.is_current(session) && matches!(self.state, PlayState::Loading | PlayState::Playing | PlayState::Paused) {
            self.state = if paused { PlayState::Paused } else { PlayState::Playing };
        }
        self.playback()
    }

    /// 曲终只消费当前会话，随后按播放顺序从目标曲目的开头播放。
    pub fn on_ended(&mut self, session: u64) -> Intent {
        self.on_ended_if(session, |_| true)
    }

    pub(crate) fn on_ended_if(&mut self, session: u64, allowed: impl Fn(&TrackKey) -> bool) -> Intent {
        if !self.is_current(session) || self.state == PlayState::Failed {
            return Intent::None;
        }
        let next = match self.play_order {
            PlayOrder::RepeatOne => self.current,
            PlayOrder::RepeatAll if self.visible_queue().take(2).count() == 1 => self.current,
            _ => self.neighbor(1, allowed),
        };
        match next {
            Some(id) => self.begin(id, false),
            None => self.stop(false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(n: u64) -> Track {
        Track {
            key: TrackKey::new(crate::provider::ids::BILIBILI, format!("BV{n:010}:{n}")),
            title: format!("曲{n}"), artist: "UP".into(), cover: String::new(), album: None, duration_ms: None,
        }
    }
    fn start(intent: Intent) -> (u64, u64) {
        match intent { Intent::Start { session, entry_id, .. } => (session, entry_id), other => panic!("期望 Start，得到 {other:?}") }
    }

    /// 不同平台的同一字符串 ID 是不同资源；同一平台同一 ID 才算重复。
    #[test]
    fn track_key_distinguishes_providers_and_round_trips() {
        let a = TrackKey::new("netease", "123");
        let b = TrackKey::new("qqmusic", "123");
        assert_ne!(a, b);
        assert_eq!(TrackKey::parse(&a.to_string()), Some(a.clone()));
        assert_eq!(TrackKey::parse("bilibili:BV1na4y1V7so:36833199198").unwrap().source_id, "BV1na4y1V7so:36833199198");
        assert_eq!(TrackKey::parse("unknown:1"), None, "未注册的来源不能成为资源键");
        assert_eq!(TrackKey::parse("netease:"), None);
        let mut s = Session::new();
        let mut other = track(1);
        other.key.provider = "netease".into();
        s.enqueue(vec![track(1), other]);
        assert!(s.duplicate_entries().is_empty());
    }

    #[test]
    fn detail_line_joins_artist_and_collection_without_repeating_the_title() {
        let mut track = track(1);
        track.artist = "UP".into();
        assert_eq!(track.detail_line(), "UP");
        track.album = Some("曲1".into());
        assert_eq!(track.detail_line(), "UP", "合集名与标题相同时不重复展示");
        track.album = Some("合集".into());
        assert_eq!(track.detail_line(), "UP · 合集");
        track.artist.clear();
        assert_eq!(track.detail_line(), "合集");
    }

    #[test]
    fn enqueue_keeps_state_and_assigns_distinct_entry_ids() {
        let mut s = Session::new();
        let a = track(1);
        let added = s.enqueue(vec![a.clone(), a.clone()]);
        assert_eq!(added.len(), 2);
        assert_ne!(added[0].entry_id, added[1].entry_id);
        assert_eq!(s.playback().state, PlayState::Idle);
    }

    #[test]
    fn stale_session_cannot_advance() {
        let mut s = Session::new();
        let items = s.enqueue(vec![track(1), track(2)]);
        let (s1, _) = start(s.play_entry(items[0].entry_id).unwrap());
        let (s2, _) = start(s.play_entry(items[1].entry_id).unwrap());
        s.on_ready(s1);
        s.on_failed(s1, "旧的失败");
        assert_eq!(s.on_ended(s1), Intent::None);
        assert_eq!(s.playback().state, PlayState::Loading);
        assert_eq!(s.playback().session, s2);
        assert!(s.playback().message.is_empty());
    }

    #[test]
    fn restricted_tracks_stay_in_queue_but_are_skipped_on_advance() {
        let mut session = Session::new();
        let entries = session.enqueue(vec![track(1), track(2), track(3)]);
        let (id, _) = start(session.play_entry(entries[0].entry_id).unwrap());
        let blocked = &entries[1].track.key;
        let (_, next) = start(session.on_ended_if(id, |key| key != blocked));
        assert_eq!(next, entries[2].entry_id);
        assert_eq!(session.queue().len(), 3);
        assert_eq!(session.neighbor(-1, |key| key != blocked), Some(entries[0].entry_id));
    }

    #[test]
    fn ended_consumed_once_and_no_auto_loop() {
        let mut s = Session::new();
        let items = s.enqueue(vec![track(1), track(2)]);
        let (s1, _) = start(s.play_entry(items[0].entry_id).unwrap());
        s.on_ready(s1);
        let intent = s.on_ended(s1);
        let (s2, e2) = start(intent.clone());
        assert_eq!(e2, items[1].entry_id);
        assert_eq!(s.on_ended(s1), Intent::None);
        assert_eq!(s.playback().session, s2);
        s.on_ready(s2);
        assert!(matches!(s.on_ended(s2), Intent::Stop { clear_current: false, .. }));
        assert_eq!(s.playback().state, PlayState::Idle);
        assert_eq!(s.on_pause(s2, false).state, PlayState::Idle);
        assert_eq!(s.on_failed(s2, "迟到错误").state, PlayState::Idle);
    }

    #[test]
    fn repeat_modes_wrap_or_repeat_only_on_ended() {
        let mut s = Session::new();
        let items = s.enqueue(vec![track(1), track(2)]);
        let first = items[0].entry_id;
        let last = items[1].entry_id;
        s.set_play_order(PlayOrder::RepeatAll);
        let (session, _) = start(s.play_entry(last).unwrap());
        assert!(s.has_next());
        assert_eq!(start(s.on_ended(session)).1, first);
        assert_eq!(start(s.previous()).1, last);
        s.set_play_order(PlayOrder::RepeatOne);
        let (session, _) = start(s.play_entry(last).unwrap());
        assert!(!s.has_next());
        let (repeated, again) = start(s.on_ended(session));
        assert_ne!(session, repeated);
        assert_eq!(again, last);
        assert_eq!(s.on_ended(session), Intent::None);
        assert_eq!(start(s.previous()).1, first);
    }

    #[test]
    fn shuffle_traverses_distinct_entries_and_tracks_queue_edits() {
        let mut s = Session::new();
        let items = s.enqueue(vec![track(1), track(1), track(2)]);
        s.set_play_order(PlayOrder::Shuffle);
        let initial = items[0].entry_id;
        s.play_entry(initial).unwrap();
        let added = s.enqueue(vec![track(3)])[0].entry_id;
        s.remove(items[2].entry_id);
        let next = start(s.next()).1;
        assert_ne!(initial, next);
        assert_eq!(start(s.previous()).1, initial);
        let mut cycle = vec![initial, start(s.next()).1, start(s.next()).1];
        assert_eq!(start(s.next()).1, initial);
        cycle.sort_unstable();
        assert_eq!(cycle, vec![initial, items[1].entry_id, added]);
    }

    #[test]
    fn failure_stays_on_entry_and_retry_uses_new_session() {
        let mut s = Session::new();
        let items = s.enqueue(vec![track(1), track(2)]);
        let (s1, e1) = start(s.play_entry(items[0].entry_id).unwrap());
        s.on_failed(s1, "音源不可用");
        let pb = s.playback();
        assert_eq!(pb.state, PlayState::Failed);
        assert_eq!(pb.entry_id, Some(e1));
        assert_eq!(pb.message, "音源不可用");
        assert_eq!(s.on_ended(s1), Intent::None);
        assert_eq!(s.on_pause(s1, false).state, PlayState::Failed);
        let (s2, e2) = start(s.retry());
        assert_eq!(e2, e1);
        assert_ne!(s2, s1);
        assert_eq!(s.playback().state, PlayState::Loading);
    }

    #[test]
    fn a_to_b_to_a_ignores_first_a_results() {
        let mut s = Session::new();
        let items = s.enqueue(vec![track(1), track(2)]);
        let (a1, ea) = start(s.play_entry(items[0].entry_id).unwrap());
        let (_b, _) = start(s.play_entry(items[1].entry_id).unwrap());
        let (a2, ea2) = start(s.play_entry(items[0].entry_id).unwrap());
        assert_eq!(ea2, ea);
        assert_ne!(a2, a1);
        s.on_ready(a1);
        assert_eq!(s.on_ended(a1), Intent::None);
        assert_eq!(s.playback().session, a2);
        assert_eq!(s.playback().state, PlayState::Loading);
    }

    #[test]
    fn manual_switch_and_ended_overlap() {
        let mut s = Session::new();
        let items = s.enqueue(vec![track(1), track(2), track(3)]);
        let (s1, _) = start(s.play_entry(items[0].entry_id).unwrap());
        let (s2, _) = start(s.play_entry(items[1].entry_id).unwrap());
        assert_eq!(s.on_ended(s1), Intent::None);
        assert_eq!(s.playback().session, s2);
        let (s3, e3) = start(s.on_ended(s2));
        assert_eq!(e3, items[2].entry_id);
        assert_eq!(s.playback().session, s3);
    }

    #[test]
    fn removing_current_stops_clears_and_removing_other_keeps_playing() {
        let mut s = Session::new();
        let items = s.enqueue(vec![track(1), track(2)]);
        let (s1, e1) = start(s.play_entry(items[0].entry_id).unwrap());
        s.on_ready(s1);
        let (removed, intent) = s.remove(items[1].entry_id);
        assert!(removed);
        assert_eq!(intent, Intent::None);
        assert_eq!(s.playback().state, PlayState::Playing);
        let (_, intent) = s.remove(e1);
        assert!(matches!(intent, Intent::Stop { clear_current: true, .. }));
        assert_eq!(s.playback().state, PlayState::Idle);
        assert_eq!(s.playback().entry_id, None);
    }

    #[test]
    fn manual_next_previous_at_boundary_do_not_stop() {
        let mut s = Session::new();
        let items = s.enqueue(vec![track(1)]);
        let (s1, _) = start(s.play_entry(items[0].entry_id).unwrap());
        s.on_ready(s1);
        assert_eq!(s.previous(), Intent::None, "队首手动上一首必须无操作");
        assert_eq!(s.next(), Intent::None, "队尾手动下一首必须无操作");
        assert_eq!(s.playback().state, PlayState::Playing);
        assert_eq!(s.playback().session, s1);
    }

    #[test]
    fn restore_uses_position_for_duplicate_cids() {
        let mut s = Session::new();
        let t = track(1);
        s.enqueue(vec![t.clone(), t.clone()]);
        s.restore(vec![t.clone(), t], Some(1), 10, 5);
        assert_eq!(s.queue().len(), 2);
        assert_eq!(s.current_index(), Some(1));
        assert_eq!(s.playback().state, PlayState::Idle);
    }
}
