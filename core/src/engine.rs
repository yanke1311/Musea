//! 编排层：把会话状态机、来源解析、媒体转发与存储接成一条业务链路。
//! 关键点：仅在用户请求播放（Intent::Start）时才取短时效音轨并登记令牌。

use crate::error::Error;
use crate::input::parse_input;
use crate::media::MediaRouter;
use crate::session::{Intent, PlayOrder, PlayState, QueueItem, Session, Track};
use crate::source::{self, PartInfo, TrackMeta};
use crate::store::{Playlist, Snapshot, Store};
use reqwest::Client;
use std::path::Path;
use std::time::Duration;
use tokio::runtime::Runtime;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct PlaybackView {
    pub state: PlayState,
    pub session: u64,
    pub entry_id: Option<u64>,
    pub track: Option<Track>,
    pub source: String,
    pub message: String,
    pub resume_ms: u64,
    pub first_cid: u64,
    pub queue_changed: bool,
    pub has_next: bool,
    pub has_previous: bool,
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
    /// 当前会话登记的令牌，切歌/停止时撤销，旧地址立即失效。
    token: Option<Uuid>,
    video_token: Option<Uuid>,
    /// 当前会话恢复播放位置，仅由播放 Begin 时消费。
    resume_ms: u64,
    #[cfg(test)]
    audio_fixture: Option<Result<reqwest::Url, Error>>,
    #[cfg(test)]
    first_part_fixture: Option<fn(&str) -> Result<u64, Error>>,
}

impl Engine {
    pub fn new(data_dir: impl AsRef<Path>) -> Result<Self, Error> {
        let runtime = Runtime::new().map_err(|e| Error::Internal(e.to_string()))?;
        let client = source::make_client()?;
        let media = MediaRouter::new(client.clone(), source::REFERER);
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

        Ok(Self {
            runtime,
            client,
            media,
            port,
            session,
            store,
            token: None,
            video_token: None,
            resume_ms: snap.progress_ms,
            #[cfg(test)]
            audio_fixture: None,
            #[cfg(test)]
            first_part_fixture: None,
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

    fn get_json(&self, path: &str, params: &[(&str, &str)]) -> Result<String, Error> {
        let url = format!("{API}{path}", API = source::API);
        let client = &self.client;
        self.runtime.block_on(async {
            client
                .get(url)
                .header("Referer", source::REFERER)
                .query(params)
                .timeout(Duration::from_secs(15))
                .send()
                .await
                .map_err(|e| Error::Network(e.to_string()))?
                .error_for_status()
                .map_err(|e| Error::Network(e.to_string()))?
                .text()
                .await
                .map_err(|e| Error::Network(e.to_string()))
        })
    }

    /// `?p=N` 导入该分 P；BV 号或未写 `?p` 缺省导入第一 P。
    pub fn open(&mut self, input: &str) -> Result<QueueSnapshot, Error> {
        let parsed = parse_input(input)?;
        let (meta, parts): (TrackMeta, Vec<PartInfo>) =
            source::fetch_view(|p, q| self.get_json(p, q), &parsed.bvid)?;
        let part = source::pick_part(&parts, parsed.part)?;
        self.remember_first_part(&parsed.bvid, &parts);
        self.enqueue(vec![Self::make_track(&parsed.bvid, &meta, part, parts.len())])
    }

    pub fn video_parts(&self, input: &str) -> Result<(TrackMeta, Vec<PartInfo>), Error> {
        let parsed = parse_input(input)?;
        let result = source::fetch_view(|p, q| self.get_json(p, q), &parsed.bvid)?;
        self.remember_first_part(&parsed.bvid, &result.1);
        Ok(result)
    }

    fn video_tracks(&self, input: &str) -> Result<Vec<Track>, Error> {
        let parsed = parse_input(input)?;
        let (meta, parts) = source::fetch_view(|p, q| self.get_json(p, q), &parsed.bvid)?;
        let selected = source::pick_part(&parts, parsed.part)?;
        self.remember_first_part(&parsed.bvid, &parts);
        let tracks = if parsed.explicit_part {
            vec![Self::make_track(&parsed.bvid, &meta, selected, parts.len())]
        } else {
            parts.iter().map(|part| Self::make_track(&parsed.bvid, &meta, part, parts.len())).collect()
        };
        Ok(tracks)
    }

    pub fn play_video(&mut self, input: &str) -> Result<(QueueSnapshot, PlaybackView), Error> {
        let tracks = self.video_tracks(input)?;
        self.enqueue_and_play(tracks)
    }

    pub fn enqueue_video(&mut self, input: &str) -> Result<(QueueSnapshot, u64), Error> {
        let tracks = self.video_tracks(input)?;
        let first = self.session.queue().len();
        let snapshot = self.enqueue(tracks)?;
        let entry_id = snapshot.queue[first].entry_id;
        Ok((snapshot, entry_id))
    }

    fn remember_first_part(&self, bvid: &str, parts: &[PartInfo]) {
        if let Ok(part) = source::pick_part(parts, 1) { self.store.remember_first_part(bvid, part.cid); }
    }

    fn enqueue(&mut self, tracks: Vec<Track>) -> Result<QueueSnapshot, Error> {
        let mut next = self.session.clone();
        next.enqueue(tracks);
        self.persist(&next)?;
        self.session = next;
        self.queue_snapshot()
    }

    fn make_track(bvid: &str, meta: &TrackMeta, part: &PartInfo, total: usize) -> Track {
        Track {
            bvid: bvid.to_owned(),
            cid: part.cid,
            title: if total > 1 { format!("{} · {}", meta.title, part.name) } else { meta.title.clone() },
            video_title: Some(meta.title.clone()),
            artist: meta.artist.clone(),
            cover: meta.cover.clone(),
        }
    }

    pub fn queue(&self) -> Result<Vec<QueueItem>, Error> {
        Ok(self.session.queue().to_vec())
    }

    pub fn queue_snapshot(&self) -> Result<QueueSnapshot, Error> {
        Ok(self.snapshot(&self.session, false, false))
    }

    /// 队列快照统一在这里构造：导航能力永远与队列当前状态一致。
    fn snapshot(&self, session: &Session, stop: bool, clear_current: bool) -> QueueSnapshot {
        QueueSnapshot {
            queue: session.queue().to_vec(),
            duplicate_count: session.duplicate_entries().len() as u64,
            stop,
            clear_current,
            has_next: session.has_next(),
            has_previous: session.has_previous(),
        }
    }

    pub fn playback(&self) -> Result<PlaybackView, Error> {
        Ok(self.view(&self.session))
    }

    fn view(&self, session: &Session) -> PlaybackView {
        let pb = session.playback();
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
            first_cid: pb.track.as_ref().and_then(|track| self.store.first_part(&track.bvid)).unwrap_or(0),
            queue_changed: false,
            track: pb.track,
            source,
            message: pb.message,
            resume_ms,
            has_next: session.has_next(),
            has_previous: session.has_previous(),
        }
    }

    fn resolve_audio(&self, track: &Track) -> Result<reqwest::Url, Error> {
        #[cfg(test)]
        if let Some(result) = &self.audio_fixture {
            return result.clone();
        }
        source::fetch_audio(|p, q| self.get_json(p, q), &track.bvid, track.cid)
    }

    pub fn publish_preview(&mut self, bvid: &str, cid: u64, source: &str) -> Result<String, Error> {
        let current = self.session.playback().track.ok_or(Error::NoVideo)?;
        if current.bvid != bvid || current.cid != cid { return Err(Error::NoVideo); }
        let url = reqwest::Url::parse(source).ok().filter(source::allowed_media).ok_or(Error::NoVideo)?;
        let token = self.media.register_video(url).map_err(Error::Internal)?;
        self.media.revoke(self.video_token.replace(token));
        Ok(self.media.video_url(self.port, token))
    }

    pub fn clear_preview(&mut self) { self.media.revoke(self.video_token.take()); }

    /// 先提交恢复位置，再变更内存会话与音源；数据库失败时保留原播放。
    fn transition(&mut self, change: impl FnOnce(&mut Session) -> Result<Intent, Error>) -> Result<PlaybackView, Error> {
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
        self.commit_transition(next, intent, resume)
    }

    fn commit_transition(&mut self, next: Session, intent: Intent, resume: u64) -> Result<PlaybackView, Error> {
        self.session = next;
        self.resume_ms = resume;
        self.media.revoke(self.token.take());
        let mut queue_changed = false;
        if let Intent::Start { session, entry_id, track, .. } = intent {
            let unresolved = track.cid == 0;
            let result = self.resolve_playing_track(entry_id, track).and_then(|track| {
                queue_changed = unresolved;
                self.resolve_audio(&track)
            })
                .and_then(|url| self.media.register(url).map_err(Error::Internal));
            match result {
                Ok(token) => self.token = Some(token),
                Err(error) => { self.session.on_failed(session, &error.user_message()); }
            }
        }
        let mut playback = self.playback()?;
        playback.queue_changed = queue_changed;
        Ok(playback)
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
        self.transition(|state| Ok(state.next()))
    }

    pub fn previous(&mut self) -> Result<PlaybackView, Error> {
        self.transition(|state| Ok(state.previous()))
    }

    pub fn retry(&mut self) -> Result<PlaybackView, Error> {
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
        self.session.on_ready(session);
        self.playback()
    }

    pub fn failed(&mut self, session: u64, reason: &str) -> Result<PlaybackView, Error> {
        self.session.on_failed(session, reason);
        self.playback()
    }

    pub fn pause(&mut self, session: u64, paused: bool) -> Result<PlaybackView, Error> {
        self.session.on_pause(session, paused);
        self.playback()
    }

    pub fn ended(&mut self, session: u64) -> Result<PlaybackView, Error> {
        self.transition(|state| Ok(state.on_ended(session)))
    }

    pub fn save_playlist(&self, name: &str) -> Result<i64, Error> {
        let tracks: Vec<Track> = self.session.queue().iter().map(|e| e.track.clone()).collect();
        self.store.save_playlist(name, &tracks)
    }

    pub fn playlists(&self) -> Result<Vec<Playlist>, Error> { self.store.playlists() }

    pub fn load_playlist(&mut self, id: i64) -> Result<QueueSnapshot, Error> {
        self.enqueue(self.store.playlist_tracks(id)?)
    }

    pub fn delete_playlist(&self, id: i64) -> Result<(), Error> { self.store.delete_playlist(id) }

    pub fn add_favorite(&self, track: &Track) -> Result<(), Error> { self.store.add_favorite(track) }
    pub fn remove_favorite(&self, bvid: &str, cid: u64) -> Result<(), Error> { self.store.remove_favorite(bvid, cid) }
    pub fn favorites(&self) -> Result<Vec<Track>, Error> { self.store.favorites() }
    pub fn is_favorite(&self, bvid: &str, cid: u64) -> Result<bool, Error> { self.store.is_favorite(bvid, cid) }

    pub fn play_favorite(&mut self, bvid: &str, cid: u64) -> Result<(QueueSnapshot, PlaybackView), Error> {
        let row = self.favorites()?.into_iter().find(|row| row.bvid == bvid && row.cid == cid)
            .ok_or(Error::NoData)?;
        let track = Self::resolve_favorite(row, |bvid| self.first_favorite_part(bvid))?;
        let existing = self.session.queue().iter().find(|row| row.track.bvid == track.bvid && row.track.cid == track.cid)
            .map(|row| row.entry_id);
        if let Some(entry) = existing {
            let playback = self.play(entry)?;
            return Ok((self.queue_snapshot()?, playback));
        }
        self.enqueue_and_play(vec![track])
    }

    pub fn play_all_favorites(&mut self) -> Result<(QueueSnapshot, PlaybackView), Error> {
        self.enqueue_and_play(self.favorites()?)
    }

    fn resolve_playing_track(&mut self, entry_id: u64, track: Track) -> Result<Track, Error> {
        if track.cid != 0 { return Ok(track); }
        let resolved = Self::resolve_favorite(track, |bvid| self.first_favorite_part(bvid))?;
        let mut next = self.session.clone();
        next.replace_track(entry_id, resolved.clone());
        self.persist_with_progress(&next, Some(self.resume_ms))?;
        self.session = next;
        self.store.remember_first_part(&resolved.bvid, resolved.cid);
        Ok(resolved)
    }

    fn first_favorite_part(&self, bvid: &str) -> Result<u64, Error> {
        #[cfg(test)]
        if let Some(resolve) = self.first_part_fixture { return resolve(bvid); }
        let (_, parts) = self.video_parts(bvid)?;
        Ok(source::pick_part(&parts, 1)?.cid)
    }

    fn resolve_favorite(mut row: Track, resolve_first: impl FnOnce(&str) -> Result<u64, Error>) -> Result<Track, Error> {
        if !crate::input::is_bvid(&row.bvid) { return Err(Error::InvalidInput); }
        if row.cid == 0 {
            row.cid = resolve_first(&row.bvid)?;
            if row.cid == 0 { return Err(Error::NoPart); }
        }
        Ok(row)
    }

    fn enqueue_and_play(&mut self, tracks: Vec<Track>) -> Result<(QueueSnapshot, PlaybackView), Error> {
        let mut next = self.session.clone();
        let added = next.enqueue(tracks);
        let intent = next.play_entry(added.first().ok_or(Error::NoData)?.entry_id)?;
        // Queue and first selection commit together, before changing the active route or memory.
        self.persist_with_progress(&next, Some(0))?;
        let playback = self.commit_transition(next, intent, 0)?;
        Ok((self.queue_snapshot()?, playback))
    }

    pub fn restore(&self) -> Result<Vec<QueueItem>, Error> {
        self.queue()
    }

    pub fn has_next(&self) -> Result<bool, Error> {
        Ok(self.session.has_next())
    }
    pub fn has_previous(&self) -> Result<bool, Error> {
        Ok(self.session.has_previous())
    }

    /// 进度回执必须携带会话号：迟到的旧回执不得覆盖新条目的进度。
    /// 会话号为 0（空闲/重启未播放）时不落盘。
    pub fn set_progress(&mut self, session: u64, ms: u64) -> Result<(), Error> {
        if session == 0 {
            return Ok(());
        }
        if self.session.accepts_progress(session) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_and_playback_view_are_consistent() {
        let mut s = Session::new();
        assert_eq!(s.playback().state, PlayState::Idle);
        let items = s.enqueue(vec![Track { bvid: "BV1".into(), cid: 1, title: "t".into(), video_title: None, artist: "a".into(), cover: String::new() }]);
        let intent = s.play_entry(items[0].entry_id).unwrap();
        assert!(matches!(intent, Intent::Start { .. }));
        assert_eq!(s.playback().state, PlayState::Loading);
    }

    fn track(cid: u64) -> Track {
        Track { bvid: "BV1na4y1V7so".into(), cid, title: format!("曲{cid}"), video_title: None, artist: "UP".into(), cover: String::new() }
    }

    #[test]
    fn enqueue_and_play_preserves_duplicate_identity_even_when_audio_fails() {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = Engine::new(dir.path()).unwrap();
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
    fn play_favorite_uses_exact_part_and_reuses_matching_entry() {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = Engine::new(dir.path()).unwrap();
        engine.audio_fixture = Some(Ok("https://cdn.bilivideo.com/test.m4s".parse().unwrap()));
        engine.add_favorite(&track(1)).unwrap();
        engine.add_favorite(&track(2)).unwrap();
        engine.enqueue(vec![track(1)]).unwrap();
        let (_, first) = engine.play_favorite(&track(2).bvid, 2).unwrap();
        assert_eq!(first.track.unwrap().cid, 2);
        let (queue, again) = engine.play_favorite(&track(2).bvid, 2).unwrap();
        assert_eq!(again.entry_id, first.entry_id);
        assert_eq!(queue.queue.iter().map(|item| item.track.cid).collect::<Vec<_>>(), vec![1, 2]);
    }

    #[test]
    fn play_all_favorites_resolves_legacy_and_commits_queue_in_order_or_not_at_all() {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = Engine::new(dir.path()).unwrap();
        engine.audio_fixture = Some(Ok("https://cdn.bilivideo.com/test.m4s".parse().unwrap()));
        let old = engine.enqueue(vec![track(9)]).unwrap().queue[0].entry_id;
        let before = engine.play(old).unwrap();
        engine.ready(before.session).unwrap();
        engine.set_progress(before.session, 42000).unwrap();
        let saved = engine.store.restore().unwrap();
        let token = engine.token;
        engine.add_favorite(&track(0)).unwrap();
        engine.add_favorite(&Track { bvid: "BV0000000001".into(), ..track(0) }).unwrap();
        engine.add_favorite(&track(2)).unwrap();
        engine.add_favorite(&track(7)).unwrap();
        engine.first_part_fixture = Some(|bvid| if bvid == track(0).bvid { Ok(1) } else { Err(Error::NoPart) });
        // Abort after rows for the old queue and earlier favorites have already been inserted.
        engine.store.conn().execute_batch("CREATE TRIGGER deny_final_favorite BEFORE INSERT ON queue_items
            WHEN NEW.cid = 7 BEGIN SELECT RAISE(ABORT, 'deny final favorite'); END;").unwrap();
        assert!(engine.play_all_favorites().is_err());
        assert_eq!(engine.store.restore().unwrap(), saved);
        assert_eq!(engine.queue().unwrap().len(), 1);
        assert_eq!(engine.token, token);
        assert_eq!(engine.playback().unwrap().session, before.session);
        engine.store.conn().execute_batch("DROP TRIGGER deny_final_favorite;").unwrap();
        let (result, playback) = engine.play_all_favorites().unwrap();
        assert_eq!(result.queue.iter().map(|item| item.track.cid).collect::<Vec<_>>(), vec![9, 1, 0, 2, 7]);
        assert_eq!(playback.entry_id, Some(result.queue[1].entry_id));
        assert_eq!(playback.track.unwrap().cid, 1);
        let saved = engine.store.restore().unwrap();
        assert_eq!((saved.current_index, saved.progress_ms), (Some(1), 0));
        let next = engine.ended(playback.session).unwrap();
        assert_eq!(next.state, PlayState::Failed);
        assert!(!next.message.is_empty());
        assert_eq!(engine.next().unwrap().track.unwrap().cid, 2);
    }

    /// 队列快照永远是完整队列（不返回增量），移除当前携带 stop + clear。
    #[test]
    fn remove_current_returns_full_snapshot_with_stop() {
        let dir = std::env::temp_dir().join(format!("musea-engine-test-{}", Uuid::new_v4()));
        let mut engine = Engine::new(&dir).unwrap();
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
            let mut engine = Engine::new(&dir).unwrap();
            let mut s = engine.session.clone();
            s.restore(vec![track(7), track(7)], Some(1), 3, 1);
            engine.persist(&s).unwrap();
            engine.session = s;
            // 上一轮运行播放中的限频落盘：直接写入存储层
            engine.core_store().set_progress(42000).unwrap();
            engine.set_volume(0.42).unwrap();
        }
        let mut engine = Engine::new(&dir).unwrap();
        engine.audio_fixture = Some(Ok("https://cdn.bilivideo.com/test.m4s".parse().unwrap()));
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
            let mut engine = Engine::new(dir.path()).unwrap();
            let queue = engine.enqueue(vec![track(1)]).unwrap().queue;
            engine.audio_fixture = Some(Ok("https://cdn.bilivideo.com/test.m4s".parse().unwrap()));
            let playing = engine.play(queue[0].entry_id).unwrap();
            engine.ready(playing.session).unwrap();
            engine.set_progress(playing.session, 21000).unwrap();
            engine.set_play_order(PlayOrder::RepeatOne).unwrap();
            let repeated = engine.ended(playing.session).unwrap();
            assert_eq!(repeated.entry_id, playing.entry_id);
            assert_ne!(repeated.session, playing.session);
            assert_eq!(repeated.resume_ms, 0);
        }
        assert_eq!(Engine::new(dir.path()).unwrap().play_order(), PlayOrder::RepeatOne);
    }

    #[test]
    fn switch_does_not_inherit_progress_even_when_resolve_fails_and_queue_changes() {
        for resolve_fails in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            {
                let mut engine = Engine::new(dir.path()).unwrap();
                let ids = engine.session.enqueue(vec![track(1), track(2)]);
                engine.persist(&engine.session).unwrap();
                let playlist = engine.save_playlist("其他曲目").unwrap();
                let source = Ok("https://cdn.bilivideo.com/test.m4s".parse().unwrap());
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
            let engine = Engine::new(dir.path()).unwrap();
            assert_eq!(engine.playback().unwrap().track.unwrap().cid, 2);
            assert_eq!(engine.resume_ms, 0);
        }
    }

    #[test]
    fn failed_switch_write_keeps_previous_playback_and_route() {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = Engine::new(dir.path()).unwrap();
        let ids = engine.session.enqueue(vec![track(1), track(2)]);
        engine.persist(&engine.session).unwrap();
        engine.audio_fixture = Some(Ok("https://cdn.bilivideo.com/test.m4s".parse().unwrap()));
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
        let mut engine = Engine::new(&dir).unwrap();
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
        let mut engine = Engine::new(&dir).unwrap();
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
        let mut engine = Engine::new(dir.path()).unwrap();
        let mut same_title = track(2);
        same_title.title = track(1).title;
        engine.session.enqueue(vec![track(1), same_title, track(1), track(3), track(3)]);
        engine.audio_fixture = Some(Ok("https://cdn.bilivideo.com/test.m4s".parse().unwrap()));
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

        let restored = Engine::new(dir.path()).unwrap();
        assert_eq!(restored.session.current_index(), Some(1));
        assert_eq!(restored.resume_ms, 42000);
    }
}
