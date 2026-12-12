//! 本地存储：rusqlite + 版本化事务迁移。
//! 只存 (bvid,cid) 与元数据，绝不存 CDN 签名地址。
//! 打开失败不自动清空/重建数据；恢复先给可见列表，不等网络。

use crate::error::Error;
use crate::session::{PlayOrder, QueueItem, Track};
use rusqlite::{Connection, OptionalExtension, Transaction, params};

pub const DATABASE_NAME: &str = "musea.db";

const SCHEMA_V1: &str = "
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS tracks (
    bvid TEXT NOT NULL, cid INTEGER NOT NULL, part INTEGER NOT NULL,
    title TEXT NOT NULL, artist TEXT NOT NULL, cover TEXT NOT NULL,
    PRIMARY KEY (bvid, cid)
);
CREATE TABLE IF NOT EXISTS playlists (
    id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS playlist_items (
    playlist_id INTEGER NOT NULL, bvid TEXT NOT NULL, cid INTEGER NOT NULL,
    position INTEGER NOT NULL, PRIMARY KEY (playlist_id, bvid, cid)
);
CREATE TABLE IF NOT EXISTS queue_items (
    position INTEGER PRIMARY KEY, bvid TEXT NOT NULL, cid INTEGER NOT NULL
);
";

/// v2：红心收藏。按 bvid 去重，position 记录收藏先后顺序。
const SCHEMA_V2: &str = "
CREATE TABLE IF NOT EXISTS favorites (
    bvid TEXT PRIMARY KEY,
    title TEXT NOT NULL, artist TEXT NOT NULL, cover TEXT NOT NULL,
    position INTEGER NOT NULL
);
";

/// v3：按 (bvid, cid) 收藏，保留旧版记录为未指定分 P 的 cid=0。
const SCHEMA_V3: &str = "
CREATE TABLE favorites_v3 (
    bvid TEXT NOT NULL, cid INTEGER NOT NULL,
    title TEXT NOT NULL, artist TEXT NOT NULL, cover TEXT NOT NULL,
    position INTEGER NOT NULL, PRIMARY KEY (bvid, cid)
);
INSERT INTO favorites_v3(bvid,cid,title,artist,cover,position)
SELECT bvid,0,title,artist,cover,position FROM favorites;
DROP TABLE favorites;
ALTER TABLE favorites_v3 RENAME TO favorites;
";

pub struct Store {
    conn: Connection,
    /// 仅测试：置位后下一次写库返回错误，用于验证失败路径的回滚。
    #[cfg(test)]
    fail_writes: std::cell::Cell<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub count: usize,
}

/// 恢复数据：可见列表 + 上次队列位置 + 进度/音量；不含任何音源 URL。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub queue: Vec<Track>,
    /// 当前项在队列中的位置。用位置而非 cid 定位，避免重复曲目恢复时选错条目。
    pub current_index: Option<usize>,
    pub progress_ms: u64,
    pub volume: f32,
    pub next_entry: u64,
    pub next_session: u64,
}

impl Store {
    /// 打开数据库并迁移到当前版本。迁移在单个事务内完成；失败时回滚且保留原文件。
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self, Error> {
        let conn = Connection::open(path).map_err(|e| Error::Storage(e.to_string()))?;
        Self::with_conn(conn)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self, Error> {
        let conn = Connection::open_in_memory().map_err(|e| Error::Storage(e.to_string()))?;
        Self::with_conn(conn)
    }

    fn with_conn(conn: Connection) -> Result<Self, Error> {
        let store = Self { conn, #[cfg(test)] fail_writes: std::cell::Cell::new(false) };
        store.migrate()?;
        Ok(store)
    }

    /// 测试专用：模拟写库失败（磁盘满 / 权限等），验证上层回滚。
    #[cfg(test)]
    pub fn set_fail_writes(&self, value: bool) {
        self.fail_writes.set(value);
    }

    fn write_guard(&self) -> Result<(), Error> {
        #[cfg(test)]
        if self.fail_writes.get() {
            return Err(Error::Storage("模拟写库失败".into()));
        }
        Ok(())
    }

    fn user_version(&self) -> Result<i64, Error> {
        self.conn.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(|e| Error::Storage(e.to_string()))
    }

    fn migrate(&self) -> Result<(), Error> {
        let version = self.user_version()?;
        if version > 3 {
            return Err(Error::Storage(format!("数据库版本 {version} 高于本程序支持的版本 3")));
        }
        let tx = self.conn.unchecked_transaction().map_err(|e| Error::Storage(e.to_string()))?;
        if version < 1 {
            tx.execute_batch(SCHEMA_V1).map_err(|e| Error::Storage(e.to_string()))?;
            tx.pragma_update(None, "user_version", 1).map_err(|e| Error::Storage(e.to_string()))?;
        }
        if version < 2 {
            tx.execute_batch(SCHEMA_V2).map_err(|e| Error::Storage(e.to_string()))?;
            tx.pragma_update(None, "user_version", 2).map_err(|e| Error::Storage(e.to_string()))?;
        }
        if version < 3 {
            tx.execute_batch(SCHEMA_V3).map_err(|e| Error::Storage(e.to_string()))?;
            tx.pragma_update(None, "user_version", 3).map_err(|e| Error::Storage(e.to_string()))?;
        }
        tx.commit().map_err(|e| Error::Storage(e.to_string()))
    }

    fn put_meta(&self, key: &str, value: &str) -> Result<(), Error> {
        self.conn
            .execute(
                "INSERT INTO meta(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                params![key, value],
            )
            .map_err(|e| Error::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn first_part(&self, bvid: &str) -> Option<u64> {
        self.get_meta(&format!("first-part:{bvid}")).ok().flatten()?.parse().ok()
    }

    pub fn remember_first_part(&self, bvid: &str, cid: u64) {
        if cid != 0 && self.first_part(bvid) != Some(cid) {
            let _ = self.put_meta(&format!("first-part:{bvid}"), &cid.to_string());
        }
    }

    fn get_meta(&self, key: &str) -> Result<Option<String>, Error> {
        self.conn
            .query_row("SELECT value FROM meta WHERE key=?1", params![key], |r| r.get(0))
            .optional()
            .map_err(|e| Error::Storage(e.to_string()))
    }

    /// 队列写入：条目、当前位置、计数与元数据全部在一个事务内落盘。
    /// `progress_ms` 为 `Some(v)` 时随同一事务原子覆盖进度（切换条目时清零用）；
    /// `None` 保持现值（仅调整队列、不涉及当前条目进度的变更）。
    pub fn save_queue(
        &self,
        queue: &[QueueItem],
        current_index: Option<usize>,
        next_entry: u64,
        next_session: u64,
        progress_ms: Option<u64>,
    ) -> Result<(), Error> {
        self.write_guard()?;
        let tx = self.conn.unchecked_transaction().map_err(|e| Error::Storage(e.to_string()))?;
        tx.execute("DELETE FROM queue_items", []).map_err(|e| Error::Storage(e.to_string()))?;
        for (index, item) in queue.iter().enumerate() {
            upsert_track_in(&tx, &item.track)?;
            tx.execute(
                "INSERT INTO queue_items(position,bvid,cid) VALUES(?1,?2,?3)",
                params![index as i64, item.track.bvid, item.track.cid as i64],
            )
            .map_err(|e| Error::Storage(e.to_string()))?;
        }
        put_meta_in(&tx, "next_entry", &next_entry.to_string())?;
        write_playback(&tx, current_index, next_session, progress_ms)?;
        tx.commit().map_err(|e| Error::Storage(e.to_string()))
    }

    pub fn save_playback(&self, current_index: Option<usize>, next_session: u64, progress_ms: u64) -> Result<(), Error> {
        self.write_guard()?;
        let tx = self.conn.unchecked_transaction().map_err(|e| Error::Storage(e.to_string()))?;
        write_playback(&tx, current_index, next_session, Some(progress_ms))?;
        tx.commit().map_err(|e| Error::Storage(e.to_string()))
    }

    pub fn volume(&self) -> Result<f32, Error> {
        Ok(self.get_meta("volume")?.and_then(|v| v.parse().ok()).unwrap_or(0.7))
    }

    pub fn play_order(&self) -> Result<PlayOrder, Error> {
        Ok(self.get_meta("play_order")?.and_then(|v| v.parse().ok()).and_then(PlayOrder::from_code).unwrap_or_default())
    }

    pub fn set_play_order(&self, order: PlayOrder) -> Result<(), Error> {
        self.write_guard()?;
        self.put_meta("play_order", &(order as u8).to_string())
    }

    /// 恢复可见列表：完全本地，不发网络请求。
    pub fn restore(&self) -> Result<Snapshot, Error> {
        let mut stmt = self.conn
            .prepare("SELECT q.bvid, q.cid, t.title, t.artist, t.cover
                      FROM queue_items q LEFT JOIN tracks t ON t.bvid=q.bvid AND t.cid=q.cid
                      ORDER BY q.position")
            .map_err(|e| Error::Storage(e.to_string()))?;
        let rows = stmt
            .query_map([], |r| {
                let cid = r.get::<_, i64>(1)? as u64;
                let bvid: String = r.get(0)?;
                let (title, artist, cover): (Option<String>, Option<String>, Option<String>) =
                    (r.get(2)?, r.get(3)?, r.get(4)?);
                Ok(Track {
                    bvid: bvid.clone(),
                    cid,
                    title: title.unwrap_or_else(|| format!("本地曲目 {bvid}")),
                    video_title: None,
                    artist: artist.unwrap_or_default(),
                    cover: cover.unwrap_or_default(),
                })
            })
            .map_err(|e| Error::Storage(e.to_string()))?;
        let mut queue = Vec::new();
        for row in rows {
            queue.push(row.map_err(|e| Error::Storage(e.to_string()))?);
        }
        let current_index = self.get_meta("current_index")?
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|i| *i < queue.len());
        Ok(Snapshot {
            queue,
            current_index,
            progress_ms: self.get_meta("progress_ms")?.and_then(|v| v.parse().ok()).unwrap_or(0),
            volume: self.volume()?,
            next_entry: self.get_meta("next_entry")?.and_then(|v| v.parse().ok()).unwrap_or(1),
            next_session: self.get_meta("next_session")?.and_then(|v| v.parse().ok()).unwrap_or(1),
        })
    }

    pub fn set_progress(&self, ms: u64) -> Result<(), Error> {
        self.write_guard()?;
        self.put_meta("progress_ms", &ms.to_string())
    }

    pub fn set_volume(&self, volume: f32) -> Result<(), Error> {
        self.write_guard()?;
        self.put_meta("volume", &volume.to_string())
    }

    /// 新建歌单，并把给定曲目作为初始内容（事务，按曲目去重）。
    pub fn save_playlist(&self, name: &str, tracks: &[Track]) -> Result<i64, Error> {
        self.write_guard()?;
        let tx = self.conn.unchecked_transaction().map_err(|e| Error::Storage(e.to_string()))?;
        tx.execute("INSERT INTO playlists(name) VALUES(?1)", params![name])
            .map_err(|e| Error::Storage(e.to_string()))?;
        let id = tx.last_insert_rowid();
        let mut seen = std::collections::HashSet::new();
        let mut position = 0i64;
        for track in tracks {
            if !seen.insert((track.bvid.as_str(), track.cid)) {
                continue;
            }
            upsert_track_in(&tx, track)?;
            tx.execute(
                "INSERT INTO playlist_items(playlist_id,bvid,cid,position) VALUES(?1,?2,?3,?4)",
                params![id, track.bvid, track.cid as i64, position],
            )
            .map_err(|e| Error::Storage(e.to_string()))?;
            position += 1;
        }
        tx.commit().map_err(|e| Error::Storage(e.to_string()))?;
        Ok(id)
    }

    pub fn playlists(&self) -> Result<Vec<Playlist>, Error> {
        let mut stmt = self.conn
            .prepare("SELECT p.id, p.name, COUNT(i.cid) FROM playlists p
                      LEFT JOIN playlist_items i ON i.playlist_id=p.id
                      GROUP BY p.id ORDER BY p.id")
            .map_err(|e| Error::Storage(e.to_string()))?;
        let rows = stmt
            .query_map([], |r| Ok(Playlist {
                id: r.get(0)?,
                name: r.get(1)?,
                count: r.get::<_, i64>(2)? as usize,
            }))
            .map_err(|e| Error::Storage(e.to_string()))?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| Error::Storage(e.to_string()))
    }

    pub fn playlist_tracks(&self, id: i64) -> Result<Vec<Track>, Error> {
        let mut stmt = self.conn
            .prepare("SELECT t.bvid, t.cid, t.title, t.artist, t.cover
                      FROM playlist_items i JOIN tracks t ON t.bvid=i.bvid AND t.cid=i.cid
                      WHERE i.playlist_id=?1 ORDER BY i.position")
            .map_err(|e| Error::Storage(e.to_string()))?;
        let rows = stmt
            .query_map(params![id], |r| Ok(Track {
                bvid: r.get(0)?,
                cid: r.get::<_, i64>(1)? as u64,
                title: r.get(2)?,
                video_title: None,
                artist: r.get(3)?,
                cover: r.get(4)?,
            }))
            .map_err(|e| Error::Storage(e.to_string()))?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| Error::Storage(e.to_string()))
    }

    pub fn delete_playlist(&self, id: i64) -> Result<(), Error> {
        let tx = self.conn.unchecked_transaction().map_err(|e| Error::Storage(e.to_string()))?;
        tx.execute("DELETE FROM playlist_items WHERE playlist_id=?1", params![id])
            .map_err(|e| Error::Storage(e.to_string()))?;
        tx.execute("DELETE FROM playlists WHERE id=?1", params![id])
            .map_err(|e| Error::Storage(e.to_string()))?;
        tx.commit().map_err(|e| Error::Storage(e.to_string()))
    }

    /// 红心收藏：按 (bvid, cid) 去重，重复收藏只刷新元数据、保持原有顺序。
    pub fn add_favorite(&self, track: &Track) -> Result<(), Error> {
        self.write_guard()?;
        let tx = self.conn.unchecked_transaction().map_err(|e| Error::Storage(e.to_string()))?;
        let max: i64 = tx
            .query_row("SELECT COALESCE(MAX(position), -1) FROM favorites", [], |r| r.get(0))
            .map_err(|e| Error::Storage(e.to_string()))?;
        tx.execute(
            "INSERT INTO favorites(bvid,cid,title,artist,cover,position) VALUES(?1,?2,?3,?4,?5,?6)
             ON CONFLICT(bvid,cid) DO UPDATE SET title=excluded.title, artist=excluded.artist, cover=excluded.cover",
            params![track.bvid, track.cid as i64, track.title, track.artist, track.cover, max + 1],
        )
        .map_err(|e| Error::Storage(e.to_string()))?;
        tx.commit().map_err(|e| Error::Storage(e.to_string()))
    }

    pub fn remove_favorite(&self, bvid: &str, cid: u64) -> Result<(), Error> {
        self.write_guard()?;
        self.conn
            .execute("DELETE FROM favorites WHERE bvid=?1 AND cid=?2", params![bvid, cid as i64])
            .map_err(|e| Error::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn favorites(&self) -> Result<Vec<Track>, Error> {
        let mut stmt = self.conn
            .prepare("SELECT bvid, cid, title, artist, cover FROM favorites ORDER BY position")
            .map_err(|e| Error::Storage(e.to_string()))?;
        let rows = stmt
            .query_map([], |r| Ok(Track {
                bvid: r.get(0)?,
                cid: r.get::<_, i64>(1)? as u64,
                title: r.get(2)?,
                video_title: None,
                artist: r.get(3)?,
                cover: r.get(4)?,
            }))
            .map_err(|e| Error::Storage(e.to_string()))?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| Error::Storage(e.to_string()))
    }

    pub fn is_favorite(&self, bvid: &str, cid: u64) -> Result<bool, Error> {
        Ok(self
            .conn
            .query_row("SELECT 1 FROM favorites WHERE bvid=?1 AND cid=?2", params![bvid, cid as i64], |_| Ok(()))
            .optional()
            .map_err(|e| Error::Storage(e.to_string()))?
            .is_some())
    }

    #[cfg(test)]
    pub fn conn(&self) -> &Connection { &self.conn }
}

fn write_playback(tx: &Transaction<'_>, current_index: Option<usize>, next_session: u64, progress_ms: Option<u64>) -> Result<(), Error> {
    put_meta_in(tx, "current_index", &current_index.map(|i| i.to_string()).unwrap_or_default())?;
    put_meta_in(tx, "next_session", &next_session.to_string())?;
    if let Some(ms) = progress_ms {
        put_meta_in(tx, "progress_ms", &ms.to_string())?;
    }
    Ok(())
}

fn put_meta_in(tx: &Transaction<'_>, key: &str, value: &str) -> Result<(), Error> {
    tx.execute(
        "INSERT INTO meta(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![key, value],
    )
    .map_err(|e| Error::Storage(e.to_string()))?;
    Ok(())
}

fn upsert_track_in(tx: &Connection, track: &Track) -> Result<(), Error> {
    tx.execute(
        "INSERT INTO tracks(bvid,cid,part,title,artist,cover) VALUES(?1,?2,?3,?4,?5,?6)
         ON CONFLICT(bvid,cid) DO UPDATE SET title=excluded.title, artist=excluded.artist, cover=excluded.cover",
        params![track.bvid, track.cid as i64, 1i64, track.title, track.artist, track.cover],
    )
    .map_err(|e| Error::Storage(e.to_string()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(n: u64) -> Track {
        Track { bvid: format!("BV{n:010}"), cid: n, title: format!("曲{n}"), video_title: None, artist: "UP".into(), cover: "https://img/cover.jpg".into() }
    }
    fn item(n: u64) -> QueueItem { QueueItem { entry_id: n, track: track(n) } }

    #[test]
    fn migration_is_idempotent_and_versioned() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(store.user_version().unwrap(), 3);
        store.migrate().unwrap();
        assert_eq!(store.user_version().unwrap(), 3);
    }

    #[test]
    fn v1_database_upgrade_preserves_library_and_playback_on_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DATABASE_NAME);
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(SCHEMA_V1).unwrap();
        conn.execute_batch("PRAGMA user_version = 1;
            INSERT INTO tracks VALUES
                ('BV0000000001', 1, 1, 'First', 'Artist', 'cover-1'),
                ('BV0000000002', 2, 1, 'Second', 'Artist', 'cover-2');
            INSERT INTO playlists VALUES (7, 'Saved');
            INSERT INTO playlist_items VALUES (7, 'BV0000000002', 2, 0);
            INSERT INTO queue_items VALUES (0, 'BV0000000001', 1), (1, 'BV0000000002', 2);
            INSERT INTO meta VALUES ('current_index', '1'), ('progress_ms', '42000'), ('volume', '0.4');")
            .unwrap();
        drop(conn);

        let first = Track { title: "First".into(), artist: "Artist".into(), cover: "cover-1".into(), ..track(1) };
        let second = Track { title: "Second".into(), artist: "Artist".into(), cover: "cover-2".into(), ..track(2) };
        for _ in 0..2 {
            let store = Store::open(&path).unwrap();
            assert_eq!(store.user_version().unwrap(), 3);
            let restored = store.restore().unwrap();
            assert_eq!(restored.queue, vec![first.clone(), second.clone()]);
            assert_eq!(restored.current_index, Some(1));
            assert_eq!(restored.progress_ms, 42000);
            assert_eq!(restored.volume, 0.4);
            assert_eq!(store.playlists().unwrap(), vec![Playlist { id: 7, name: "Saved".into(), count: 1 }]);
            assert_eq!(store.playlist_tracks(7).unwrap(), vec![second.clone()]);
            assert!(store.favorites().unwrap().is_empty());
        }
    }

    #[test]
    fn v2_favorites_migrate_with_metadata_and_order() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(SCHEMA_V1).unwrap();
        conn.execute_batch(SCHEMA_V2).unwrap();
        conn.execute_batch("PRAGMA user_version = 2;
            INSERT INTO favorites VALUES ('BV0000000001', '第一首', 'UP', 'cover-1', 8);
            INSERT INTO favorites VALUES ('BV0000000002', '第二首', 'UP', 'cover-2', 5);")
            .unwrap();
        let store = Store::with_conn(conn).unwrap();
        let rows = store.favorites().unwrap();
        assert_eq!(store.user_version().unwrap(), 3);
        assert_eq!(rows.iter().map(|row| (row.bvid.as_str(), row.cid, row.title.as_str(), row.artist.as_str(), row.cover.as_str())).collect::<Vec<_>>(),
                   vec![("BV0000000002", 0, "第二首", "UP", "cover-2"), ("BV0000000001", 0, "第一首", "UP", "cover-1")]);
    }

    #[test]
    fn rejects_future_version_without_touching_data() {
        let store = Store::open_in_memory().unwrap();
        store.conn().execute_batch("PRAGMA user_version = 99;").unwrap();
        assert!(matches!(store.migrate(), Err(Error::Storage(_))));
    }

    #[test]
    fn favorites_upsert_keep_order_and_remove() {
        let store = Store::open_in_memory().unwrap();
        let part = track(2);
        let sibling = Track { cid: u64::MAX, ..part.clone() };
        let legacy = Track { cid: 0, ..part.clone() };
        for row in [&part, &sibling, &legacy] {
            store.add_favorite(row).unwrap();
        }
        let updated = Track { title: "新版标题".into(), ..part.clone() };
        store.add_favorite(&updated).unwrap();
        assert_eq!(store.favorites().unwrap(), vec![updated, sibling.clone(), legacy]);
        assert!(store.is_favorite(&part.bvid, part.cid).unwrap());
        assert!(!store.is_favorite(&part.bvid, 1).unwrap());
        store.remove_favorite(&part.bvid, part.cid).unwrap();
        assert!(!store.is_favorite(&part.bvid, part.cid).unwrap());
        assert!(store.is_favorite(&sibling.bvid, sibling.cid).unwrap());
        assert_eq!(store.favorites().unwrap().len(), 2);
        store.set_fail_writes(true);
        assert!(store.add_favorite(&part).is_err());
        assert!(store.remove_favorite(&sibling.bvid, sibling.cid).is_err());
        assert!(!store.is_favorite(&part.bvid, part.cid).unwrap());
        assert!(store.is_favorite(&sibling.bvid, sibling.cid).unwrap());
    }

    #[test]
    fn queue_roundtrip_without_source_url() {
        let store = Store::open_in_memory().unwrap();
        let queue = vec![item(1), item(2), item(1)];
        store.save_queue(&queue, Some(1), 10, 7, None).unwrap();
        let snap = store.restore().unwrap();
        assert_eq!(snap.queue.len(), 3);
        assert_eq!(snap.queue[1].title, "曲2");
        // 当前项按位置恢复，重复曲目也能定位到第二条
        assert_eq!(snap.current_index, Some(1));
        assert_eq!(snap.next_entry, 10);
        assert_eq!(snap.next_session, 7);
        assert_eq!(snap.volume, 0.7);
        let cols: Vec<String> = store.conn()
            .prepare("PRAGMA table_info(tracks)").unwrap()
            .query_map([], |r| r.get(1)).unwrap()
            .map(|r| r.unwrap()).collect();
        assert!(!cols.iter().any(|c| c.contains("url") || c.contains("source")));
    }

    #[test]
    fn current_index_out_of_range_falls_back_to_none() {
        let store = Store::open_in_memory().unwrap();
        store.save_queue(&[item(1)], Some(4), 2, 2, None).unwrap();
        assert_eq!(store.restore().unwrap().current_index, None);
    }

    /// 进度覆盖与队列同一事务落盘：显式给出即覆盖，未给出保持现值。
    /// 这是「切到 B 后立刻退出，B 不继承 A 的 42 秒」的存储层保证。
    #[test]
    fn save_queue_overwrites_progress_atomically_only_when_given() {
        let store = Store::open_in_memory().unwrap();
        store.set_progress(42000).unwrap();
        store.save_queue(&[item(1), item(2)], Some(1), 3, 2, None).unwrap();
        assert_eq!(store.restore().unwrap().progress_ms, 42000, "未显式给出的进度必须保持现值");
        store.save_queue(&[item(1), item(2)], Some(1), 3, 2, Some(0)).unwrap();
        assert_eq!(store.restore().unwrap().progress_ms, 0, "切换条目时进度必须原子清零");
    }

    #[test]
    fn playback_checkpoint_does_not_write_queue_or_tracks() {
        let store = Store::open_in_memory().unwrap();
        store.save_queue(&[item(1), item(2)], Some(0), 3, 2, Some(42000)).unwrap();
        store.conn().execute_batch("\
            CREATE TRIGGER deny_queue_delete BEFORE DELETE ON queue_items
                BEGIN SELECT RAISE(ABORT, 'queue delete'); END;
            CREATE TRIGGER deny_queue_insert BEFORE INSERT ON queue_items
                BEGIN SELECT RAISE(ABORT, 'queue insert'); END;
            CREATE TRIGGER deny_queue_update BEFORE UPDATE ON queue_items
                BEGIN SELECT RAISE(ABORT, 'queue update'); END;
            CREATE TRIGGER deny_track_insert BEFORE INSERT ON tracks
                BEGIN SELECT RAISE(ABORT, 'track insert'); END;
            CREATE TRIGGER deny_track_update BEFORE UPDATE ON tracks
                BEGIN SELECT RAISE(ABORT, 'track update'); END;
            CREATE TRIGGER deny_track_delete BEFORE DELETE ON tracks
                BEGIN SELECT RAISE(ABORT, 'track delete'); END;
        ").unwrap();
        store.save_playback(Some(1), 3, 0).unwrap();
        let restored = store.restore().unwrap();
        assert_eq!(restored.queue, vec![track(1), track(2)]);
        assert_eq!((restored.current_index, restored.progress_ms, restored.next_session), (Some(1), 0, 3));
    }

    /// 写库失败注入：save_queue 与歌单写入都返回错误，磁盘状态保持原样。
    #[test]
    fn injected_write_failure_reports_error_without_changes() {
        let store = Store::open_in_memory().unwrap();
        store.set_fail_writes(true);
        assert!(store.save_queue(&[item(1)], Some(0), 2, 2, None).is_err());
        assert!(store.save_playlist("歌单", &[track(1)]).is_err());
        assert!(store.set_progress(1000).is_err());
        store.set_fail_writes(false);
        assert!(store.save_queue(&[item(1)], Some(0), 2, 2, None).is_ok());
    }

    #[test]
    fn playlist_crud_deduplicates_tracks() {
        let store = Store::open_in_memory().unwrap();
        let id = store.save_playlist("我喜欢的", &[track(1), track(1), track(2)]).unwrap();
        let lists = store.playlists().unwrap();
        assert_eq!(lists.len(), 1);
        assert_eq!(lists[0].count, 2);
        let tracks = store.playlist_tracks(id).unwrap();
        assert_eq!(tracks.iter().map(|t| t.cid).collect::<Vec<_>>(), vec![1, 2]);
        store.delete_playlist(id).unwrap();
        assert!(store.playlists().unwrap().is_empty());
    }

    #[test]
    fn progress_and_volume_are_persisted() {
        let store = Store::open_in_memory().unwrap();
        store.set_progress(42000).unwrap();
        store.set_volume(0.33).unwrap();
        let snap = store.restore().unwrap();
        assert_eq!(snap.progress_ms, 42000);
        assert!((snap.volume - 0.33).abs() < 1e-6);
    }

    #[test]
    fn restore_empty_database_is_safe() {
        let store = Store::open_in_memory().unwrap();
        let snap = store.restore().unwrap();
        assert!(snap.queue.is_empty());
        assert_eq!(snap.current_index, None);
    }
}
