//! 本地存储：rusqlite + 版本化事务迁移。
//! V4：资源按 (provider_id, source_id) 唯一，其余表通过内部 track_id 关联。
//! 只存资源身份与元数据，绝不存 CDN 签名地址或登录凭证。
//! 打开失败不自动清空/重建数据；恢复先给可见列表，不等网络。

use crate::error::Error;
use crate::session::{PlayOrder, QueueItem, Track, TrackKey};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub const DATABASE_NAME: &str = "musea.db";
pub const SCHEMA_VERSION: i64 = 4;

#[cfg(test)]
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

/// v4 资源表。`*_v4` 是迁移期间的临时名，切换正式表名前由外键引用。
const TRACKS_V4: &str = "
CREATE TABLE tracks_v4 (
    id INTEGER PRIMARY KEY,
    provider_id TEXT NOT NULL,
    source_id TEXT NOT NULL,
    title TEXT NOT NULL,
    artist TEXT NOT NULL DEFAULT '',
    cover TEXT NOT NULL DEFAULT '',
    album_id TEXT,
    album_name TEXT,
    duration_ms INTEGER,
    UNIQUE (provider_id, source_id),
    CHECK (length(provider_id) > 0),
    CHECK (length(source_id) > 0),
    CHECK (duration_ms IS NULL OR duration_ms >= 0)
);
";

const MIGRATION_V4: &str = "
CREATE TABLE queue_items_v4 (
    position INTEGER PRIMARY KEY, track_id INTEGER NOT NULL,
    FOREIGN KEY (track_id) REFERENCES tracks_v4(id)
);
CREATE TABLE playlist_items_v4 (
    playlist_id INTEGER NOT NULL, track_id INTEGER NOT NULL, position INTEGER NOT NULL,
    PRIMARY KEY (playlist_id, track_id),
    FOREIGN KEY (playlist_id) REFERENCES playlists(id) ON DELETE CASCADE,
    FOREIGN KEY (track_id) REFERENCES tracks_v4(id)
);
CREATE TABLE favorites_v4 (
    track_id INTEGER PRIMARY KEY, position INTEGER NOT NULL,
    FOREIGN KEY (track_id) REFERENCES tracks_v4(id)
);

-- 旧资源：bvid + cid → bilibili:BV:cid。cid=0 的历史收藏原样保留，由 B 站插件延迟解析。
INSERT INTO tracks_v4(provider_id, source_id, title, artist, cover)
SELECT 'bilibili', bvid || ':' || CAST(cid AS TEXT), title, artist, cover FROM tracks;

-- 独立收藏：收藏表自带元数据，资源不一定已在 tracks 里，只遍历 tracks 会漏掉它们。
INSERT INTO tracks_v4(provider_id, source_id, title, artist, cover)
SELECT 'bilibili', bvid || ':' || CAST(cid AS TEXT), title, artist, cover FROM favorites f
WHERE NOT EXISTS (SELECT 1 FROM tracks_v4 t
    WHERE t.provider_id = 'bilibili' AND t.source_id = f.bvid || ':' || CAST(f.cid AS TEXT));

-- 孤立的队列/歌单引用（旧库允许没有 tracks 行）：补一条占位资源，不丢位置。
INSERT INTO tracks_v4(provider_id, source_id, title, artist, cover)
SELECT DISTINCT 'bilibili', bvid || ':' || CAST(cid AS TEXT), '本地曲目 ' || bvid, '', ''
FROM queue_items
WHERE NOT EXISTS (SELECT 1 FROM tracks_v4 t
    WHERE t.provider_id = 'bilibili' AND t.source_id = queue_items.bvid || ':' || CAST(queue_items.cid AS TEXT));
INSERT INTO tracks_v4(provider_id, source_id, title, artist, cover)
SELECT DISTINCT 'bilibili', bvid || ':' || CAST(cid AS TEXT), '本地曲目 ' || bvid, '', ''
FROM playlist_items
WHERE NOT EXISTS (SELECT 1 FROM tracks_v4 t
    WHERE t.provider_id = 'bilibili' AND t.source_id = playlist_items.bvid || ':' || CAST(playlist_items.cid AS TEXT));

-- 队列按位置一一对应；同一资源多次出现保留多条。
INSERT INTO queue_items_v4(position, track_id)
SELECT q.position, t.id FROM queue_items q JOIN tracks_v4 t
    ON t.provider_id = 'bilibili' AND t.source_id = q.bvid || ':' || CAST(q.cid AS TEXT);
INSERT INTO playlist_items_v4(playlist_id, track_id, position)
SELECT p.playlist_id, t.id, p.position FROM playlist_items p JOIN tracks_v4 t
    ON t.provider_id = 'bilibili' AND t.source_id = p.bvid || ':' || CAST(p.cid AS TEXT);
INSERT INTO favorites_v4(track_id, position)
SELECT t.id, f.position FROM favorites f JOIN tracks_v4 t
    ON t.provider_id = 'bilibili' AND t.source_id = f.bvid || ':' || CAST(f.cid AS TEXT);
";

/// 切换正式表名。SQLite 重命名 tracks_v4 时会把其他表里的外键引用一并改写。
const SWITCH_V4: &str = "
DROP TABLE queue_items;
DROP TABLE playlist_items;
DROP TABLE favorites;
DROP TABLE tracks;
ALTER TABLE tracks_v4 RENAME TO tracks;
ALTER TABLE queue_items_v4 RENAME TO queue_items;
ALTER TABLE playlist_items_v4 RENAME TO playlist_items;
ALTER TABLE favorites_v4 RENAME TO favorites;
CREATE TABLE recent_tracks (
    track_id INTEGER PRIMARY KEY, played_at_ms INTEGER NOT NULL,
    FOREIGN KEY (track_id) REFERENCES tracks(id)
);
";

/// 全新安装直接建 V4（结构与迁移结果一致）。
const SCHEMA_V4: &str = "
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE tracks (
    id INTEGER PRIMARY KEY,
    provider_id TEXT NOT NULL,
    source_id TEXT NOT NULL,
    title TEXT NOT NULL,
    artist TEXT NOT NULL DEFAULT '',
    cover TEXT NOT NULL DEFAULT '',
    album_id TEXT,
    album_name TEXT,
    duration_ms INTEGER,
    UNIQUE (provider_id, source_id),
    CHECK (length(provider_id) > 0),
    CHECK (length(source_id) > 0),
    CHECK (duration_ms IS NULL OR duration_ms >= 0)
);
CREATE TABLE playlists (
    id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL
);
CREATE TABLE playlist_items (
    playlist_id INTEGER NOT NULL, track_id INTEGER NOT NULL, position INTEGER NOT NULL,
    PRIMARY KEY (playlist_id, track_id),
    FOREIGN KEY (playlist_id) REFERENCES playlists(id) ON DELETE CASCADE,
    FOREIGN KEY (track_id) REFERENCES tracks(id)
);
CREATE TABLE queue_items (
    position INTEGER PRIMARY KEY, track_id INTEGER NOT NULL,
    FOREIGN KEY (track_id) REFERENCES tracks(id)
);
CREATE TABLE favorites (
    track_id INTEGER PRIMARY KEY, position INTEGER NOT NULL,
    FOREIGN KEY (track_id) REFERENCES tracks(id)
);
CREATE TABLE recent_tracks (
    track_id INTEGER PRIMARY KEY, played_at_ms INTEGER NOT NULL,
    FOREIGN KEY (track_id) REFERENCES tracks(id)
);
";

/// 最近播放最多保留的不同资源数。
pub const RECENT_LIMIT: usize = 300;

pub struct Store {
    conn: Connection,
    /// 本次打开若执行了旧库升级，记录升级前生成的备份。
    backup_taken: Option<Backup>,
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
    /// 当前项在队列中的位置。用位置而非资源 ID 定位，避免重复曲目恢复时选错条目。
    pub current_index: Option<usize>,
    pub progress_ms: u64,
    pub volume: f32,
    pub next_entry: u64,
    pub next_session: u64,
}

/// 升级前的原始数据库备份。旧版拒绝打开高于 V3 的库，降级只能靠恢复它。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backup {
    pub path: PathBuf,
    pub from_version: i64,
}

impl Store {
    /// 打开数据库并迁移到当前版本。旧库先做一致性备份，再在单个事务内迁移；
    /// 失败时回滚且保留原文件。
    pub fn open(path: impl AsRef<Path>) -> Result<Self, Error> {
        let path = path.as_ref();
        let conn = Connection::open(path).map_err(|e| Error::Storage(e.to_string()))?;
        Self::with_conn(conn, Some(path))
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self, Error> {
        let conn = Connection::open_in_memory().map_err(|e| Error::Storage(e.to_string()))?;
        Self::with_conn(conn, None)
    }

    fn with_conn(conn: Connection, path: Option<&Path>) -> Result<Self, Error> {
        // 外键只能在事务之外启用；之后所有级联删除与引用校验才真正生效。
        conn.pragma_update(None, "foreign_keys", "ON").map_err(|e| Error::Storage(e.to_string()))?;
        let store = Self { conn, backup_taken: None, #[cfg(test)] fail_writes: std::cell::Cell::new(false) };
        let backup = store.migrate(path)?;
        Ok(Self { backup_taken: backup, ..store })
    }

    /// 本次打开是否创建了升级备份。
    pub fn backup(&self) -> Option<&Backup> { self.backup_taken.as_ref() }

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

    /// 迁移入口：返回备份信息（无需备份时为 None）。
    fn migrate(&self, path: Option<&Path>) -> Result<Option<Backup>, Error> {
        let version = self.user_version()?;
        if version > SCHEMA_VERSION {
            return Err(Error::Storage(format!("数据库版本 {version} 高于本程序支持的版本 {SCHEMA_VERSION}")));
        }
        if version == SCHEMA_VERSION { return Ok(None); }
        // 旧库升级前先做一致性备份（VACUUM INTO 会合并 WAL 内容，比直接复制主文件可靠）。
        // 备份失败不得继续破坏性迁移。
        let backup = match (path, version) {
            (Some(path), 1..) => Some(self.backup_before(path, version)?),
            _ => None,
        };
        let tx = self.conn.unchecked_transaction().map_err(|e| Error::Storage(e.to_string()))?;
        if version == 0 {
            // 全新安装直接建 V4。
            tx.execute_batch(SCHEMA_V4).map_err(|e| Error::Storage(e.to_string()))?;
        } else {
            // 旧库先补齐到 V3，再做资源迁移。
            if version < 2 {
                tx.execute_batch(SCHEMA_V2).map_err(|e| Error::Storage(e.to_string()))?;
            }
            if version < 3 {
                tx.execute_batch(SCHEMA_V3).map_err(|e| Error::Storage(e.to_string()))?;
            }
            self.migrate_v4(&tx)?;
        }
        tx.pragma_update(None, "user_version", SCHEMA_VERSION).map_err(|e| Error::Storage(e.to_string()))?;
        tx.commit().map_err(|e| Error::Storage(e.to_string()))?;
        Ok(backup)
    }

    fn backup_before(&self, path: &Path, version: i64) -> Result<Backup, Error> {
        let mut target = path.to_path_buf();
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("musea");
        target.set_file_name(format!("{stem}.v{version}.bak"));
        // 降级后再次升级，或上一次升级失败，均保留旧的恢复点。
        if target.exists() {
            target.set_file_name(format!("{stem}.v{version}.{}.bak", uuid::Uuid::new_v4()));
        }
        // VACUUM INTO 输出的是已合并 WAL 的一致快照；不能在事务内执行。
        self.conn.execute("VACUUM INTO ?1", params![target.to_string_lossy()]).map_err(|e| Error::Storage(e.to_string()))?;
        if !target.exists() {
            return Err(Error::Storage("数据库备份未生成".into()));
        }
        Ok(Backup { path: target, from_version: version })
    }

    /// V3 → V4：建新表、搬资源、核对数量与顺序，全部通过才切换正式表名。
    /// 任何一步失败都由外层事务回滚，旧表原样保留。
    fn migrate_v4(&self, tx: &Transaction<'_>) -> Result<(), Error> {
        let count = |table: &str| -> Result<i64, Error> {
            tx.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)).map_err(|e| Error::Storage(e.to_string()))
        };
        let before = (count("tracks")?, count("queue_items")?, count("playlist_items")?, count("favorites")?);
        tx.execute_batch(TRACKS_V4).map_err(|e| Error::Storage(e.to_string()))?;
        tx.execute_batch(MIGRATION_V4).map_err(|e| Error::Storage(e.to_string()))?;
        let after = (count("tracks_v4")?, count("queue_items_v4")?, count("playlist_items_v4")?, count("favorites_v4")?);
        // 队列、歌单、收藏的条目数必须一条不少；资源表只多不少（独立收藏与孤立引用会补齐）。
        if after.1 != before.1 || after.2 != before.2 || after.3 != before.3 || after.0 < before.0 {
            return Err(Error::Storage(format!(
                "数据库迁移校验失败：资源 {}→{}，队列 {}→{}，歌单 {}→{}，收藏 {}→{}，已回滚",
                before.0, after.0, before.1, after.1, before.2, after.2, before.3, after.3
            )));
        }
        // 每个旧资源都必须有对应的新资源，且身份逐条一致。
        let unmapped: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM tracks t WHERE NOT EXISTS (
                    SELECT 1 FROM tracks_v4 v WHERE v.provider_id = 'bilibili'
                        AND v.source_id = t.bvid || ':' || CAST(t.cid AS TEXT))",
                [],
                |r| r.get(0),
            )
            .map_err(|e| Error::Storage(e.to_string()))?;
        if unmapped != 0 {
            return Err(Error::Storage(format!("数据库迁移校验失败：{unmapped} 个资源未能映射，已回滚")));
        }
        tx.execute_batch(SWITCH_V4).map_err(|e| Error::Storage(e.to_string()))?;
        let violations: i64 = tx
            .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| r.get(0))
            .map_err(|e| Error::Storage(e.to_string()))?;
        if violations != 0 {
            return Err(Error::Storage(format!("数据库迁移校验失败：{violations} 处引用不完整，已回滚")));
        }
        Ok(())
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

    /// 首 P 解析成功后，把历史「整部视频」收藏归并到实际首 P，队列与歌单的行不移动。
    pub fn remember_first_part(&self, bvid: &str, cid: u64) -> Result<(), Error> {
        if cid == 0 { return Err(Error::NoPart); }
        let old = format!("{bvid}:0");
        if self.first_part(bvid) == Some(cid)
            && !self.is_favorite(&TrackKey::new("bilibili", &old))? { return Ok(()); }
        self.write_guard()?;
        let tx = self.conn.unchecked_transaction().map_err(|e| Error::Storage(e.to_string()))?;
        put_meta_in(&tx, &format!("first-part:{bvid}"), &cid.to_string())?;
        let resolved = format!("{bvid}:{cid}");
        tx.execute("INSERT INTO tracks(provider_id,source_id,title,artist,cover,album_name,duration_ms)
            SELECT provider_id,?2,title,artist,cover,album_name,duration_ms FROM tracks
            WHERE provider_id='bilibili' AND source_id=?1 AND id IN (SELECT track_id FROM favorites)
            ON CONFLICT(provider_id,source_id) DO NOTHING", params![old, resolved])
            .map_err(|e| Error::Storage(e.to_string()))?;
        tx.execute("INSERT INTO favorites(track_id,position)
            SELECT dest.id,f.position FROM favorites f
            JOIN tracks src ON f.track_id=src.id
            JOIN tracks dest ON src.provider_id=dest.provider_id
            WHERE src.provider_id='bilibili' AND src.source_id=?1 AND dest.source_id=?2
            ON CONFLICT(track_id) DO UPDATE SET position=MIN(favorites.position,excluded.position)", params![old,resolved])
            .map_err(|e| Error::Storage(e.to_string()))?;
        tx.execute("DELETE FROM favorites WHERE track_id=(SELECT id FROM tracks WHERE provider_id='bilibili' AND source_id=?1)", [&old])
            .map_err(|e| Error::Storage(e.to_string()))?;
        tx.commit().map_err(|e| Error::Storage(e.to_string()))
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
            let id = upsert_track(&tx, &item.track)?;
            tx.execute("INSERT INTO queue_items(position,track_id) VALUES(?1,?2)", params![index as i64, id])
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
    /// 外键保证队列行一定对应资源；左侧连接只是防御旧库残留，缺元数据时用占位标题。
    pub fn restore(&self) -> Result<Snapshot, Error> {
        let mut stmt = self.conn
            .prepare("SELECT t.provider_id, t.source_id, t.title, t.artist, t.cover, t.album_name, t.duration_ms
                      FROM queue_items q LEFT JOIN tracks t ON t.id=q.track_id
                      ORDER BY q.position")
            .map_err(|e| Error::Storage(e.to_string()))?;
        let rows = stmt
            .query_map([], |r| {
                // 资源行缺失时给出一个空来源的占位，随后被过滤掉。
                if r.get::<_, Option<String>>(1)?.is_none() {
                    return Ok(Track { key: TrackKey::new("", ""), title: String::new(), artist: String::new(), cover: String::new(), album: None, duration_ms: None });
                }
                track_row(r)
            })
            .map_err(|e| Error::Storage(e.to_string()))?;
        let mut queue = Vec::new();
        for row in rows {
            let track = row.map_err(|e| Error::Storage(e.to_string()))?;
            if !track.key.provider.is_empty() { queue.push(track); }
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

    /// 新建歌单，并把给定曲目作为初始内容（事务，按资源去重）。
    pub fn save_playlist(&self, name: &str, tracks: &[Track]) -> Result<i64, Error> {
        self.write_guard()?;
        let tx = self.conn.unchecked_transaction().map_err(|e| Error::Storage(e.to_string()))?;
        tx.execute("INSERT INTO playlists(name) VALUES(?1)", params![name])
            .map_err(|e| Error::Storage(e.to_string()))?;
        let id = tx.last_insert_rowid();
        let mut seen = HashSet::new();
        let mut position = 0i64;
        for track in tracks {
            if !seen.insert(track.key.clone()) { continue; }
            let track_id = upsert_track(&tx, track)?;
            tx.execute(
                "INSERT INTO playlist_items(playlist_id,track_id,position) VALUES(?1,?2,?3)",
                params![id, track_id, position],
            )
            .map_err(|e| Error::Storage(e.to_string()))?;
            position += 1;
        }
        tx.commit().map_err(|e| Error::Storage(e.to_string()))?;
        Ok(id)
    }

    pub fn playlists(&self) -> Result<Vec<Playlist>, Error> {
        let mut stmt = self.conn
            .prepare("SELECT p.id, p.name, COUNT(i.track_id) FROM playlists p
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
            .prepare("SELECT t.provider_id, t.source_id, t.title, t.artist, t.cover, t.album_name, t.duration_ms
                      FROM playlist_items i JOIN tracks t ON t.id=i.track_id
                      WHERE i.playlist_id=?1 ORDER BY i.position")
            .map_err(|e| Error::Storage(e.to_string()))?;
        let rows = stmt.query_map(params![id], track_row).map_err(|e| Error::Storage(e.to_string()))?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| Error::Storage(e.to_string()))
    }

    pub fn delete_playlist(&self, id: i64) -> Result<(), Error> {
        self.conn.execute("DELETE FROM playlists WHERE id=?1", params![id]).map_err(|e| Error::Storage(e.to_string()))?;
        Ok(())
    }

    /// 红心收藏：按资源去重，重复收藏只刷新元数据、保持原有顺序。
    pub fn add_favorite(&self, track: &Track) -> Result<(), Error> {
        self.write_guard()?;
        let tx = self.conn.unchecked_transaction().map_err(|e| Error::Storage(e.to_string()))?;
        let track_id = upsert_track(&tx, track)?;
        let max: i64 = tx
            .query_row("SELECT COALESCE(MAX(position), -1) FROM favorites", [], |r| r.get(0))
            .map_err(|e| Error::Storage(e.to_string()))?;
        tx.execute(
            "INSERT INTO favorites(track_id,position) VALUES(?1,?2) ON CONFLICT(track_id) DO NOTHING",
            params![track_id, max + 1],
        )
        .map_err(|e| Error::Storage(e.to_string()))?;
        tx.commit().map_err(|e| Error::Storage(e.to_string()))
    }

    pub fn remove_favorite(&self, key: &TrackKey) -> Result<(), Error> {
        self.write_guard()?;
        self.conn
            .execute(
                "DELETE FROM favorites WHERE track_id=(SELECT id FROM tracks WHERE provider_id=?1 AND source_id=?2)",
                params![key.provider, key.source_id],
            )
            .map_err(|e| Error::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn favorites(&self) -> Result<Vec<Track>, Error> {
        let mut stmt = self.conn
            .prepare("SELECT t.provider_id, t.source_id, t.title, t.artist, t.cover, t.album_name, t.duration_ms
                      FROM favorites f JOIN tracks t ON t.id=f.track_id ORDER BY f.position")
            .map_err(|e| Error::Storage(e.to_string()))?;
        let rows = stmt.query_map([], track_row).map_err(|e| Error::Storage(e.to_string()))?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| Error::Storage(e.to_string()))
    }

    pub fn is_favorite(&self, key: &TrackKey) -> Result<bool, Error> {
        Ok(self
            .conn
            .query_row(
                "SELECT 1 FROM favorites f JOIN tracks t ON t.id=f.track_id WHERE t.provider_id=?1 AND t.source_id=?2",
                params![key.provider, key.source_id],
                |_| Ok(()),
            )
            .optional()
            .map_err(|e| Error::Storage(e.to_string()))?
            .is_some())
    }

    /// 记录一次有效播放：同一资源只保留最后一次时间，不记播放明细。
    /// 时间戳严格单调递增：同一毫秒内的连续播放也能保持先后顺序。
    pub fn note_played(&self, track: &Track) -> Result<(), Error> {
        self.write_guard()?;
        let tx = self.conn.unchecked_transaction().map_err(|e| Error::Storage(e.to_string()))?;
        let track_id = upsert_track(&tx, track)?;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
        let latest: i64 = tx.query_row("SELECT COALESCE(MAX(played_at_ms), 0) FROM recent_tracks", [], |r| r.get(0))
            .map_err(|e| Error::Storage(e.to_string()))?;
        tx.execute(
            "INSERT INTO recent_tracks(track_id,played_at_ms) VALUES(?1,?2)
             ON CONFLICT(track_id) DO UPDATE SET played_at_ms=excluded.played_at_ms",
            params![track_id, now.max(latest.saturating_add(1))],
        )
        .map_err(|e| Error::Storage(e.to_string()))?;
        // 只保留最近 RECENT_LIMIT 首；更早的记录不再展示。
        tx.execute(
            "DELETE FROM recent_tracks WHERE track_id IN (
                SELECT track_id FROM recent_tracks ORDER BY played_at_ms DESC LIMIT -1 OFFSET ?1)",
            params![RECENT_LIMIT as i64],
        )
        .map_err(|e| Error::Storage(e.to_string()))?;
        tx.commit().map_err(|e| Error::Storage(e.to_string()))
    }

    /// 最近播放，最近的在前。
    pub fn recent(&self, limit: usize) -> Result<Vec<Track>, Error> {
        let mut stmt = self.conn
            .prepare("SELECT t.provider_id, t.source_id, t.title, t.artist, t.cover, t.album_name, t.duration_ms
                      FROM recent_tracks r JOIN tracks t ON t.id=r.track_id
                      ORDER BY r.played_at_ms DESC, r.track_id DESC LIMIT ?1")
            .map_err(|e| Error::Storage(e.to_string()))?;
        let rows = stmt.query_map(params![limit as i64], track_row).map_err(|e| Error::Storage(e.to_string()))?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| Error::Storage(e.to_string()))
    }

    /// 插件启用状态。没有记录的内置插件视为启用。
    pub fn provider_enabled(&self, id: &str) -> Result<bool, Error> {
        Ok(self.get_meta(&format!("provider.{id}.enabled"))?.map(|v| v != "0").unwrap_or(true))
    }

    pub fn set_provider_enabled(&self, id: &str, enabled: bool) -> Result<(), Error> {
        self.write_guard()?;
        self.put_meta(&format!("provider.{id}.enabled"), if enabled { "1" } else { "0" })
    }

    /// 首页问候使用的昵称来源（插件 ID）；为空表示按默认优先级自动选择。
    pub fn preferred_name_provider(&self) -> Result<String, Error> {
        Ok(self.get_meta("provider.preferred_name")?.unwrap_or_default())
    }

    pub fn set_preferred_name_provider(&self, id: &str) -> Result<(), Error> {
        self.write_guard()?;
        self.put_meta("provider.preferred_name", id)
    }

    /// 音乐现场的内置精品补充策略（少量补充 / 仅候选不足时 / 不使用）。
    pub fn curated_mode(&self) -> Result<String, Error> {
        Ok(self.get_meta("discovery.live.curated_mode")?.unwrap_or_else(|| "light".into()))
    }

    pub fn playable_only(&self) -> Result<bool, Error> {
        Ok(self.get_meta("discovery.playable_only")?.as_deref() != Some("off"))
    }

    pub fn set_playable_only(&self, enabled: bool) -> Result<(), Error> {
        self.write_guard()?;
        self.put_meta("discovery.playable_only", if enabled { "on" } else { "off" })
    }

    pub fn set_curated_mode(&self, mode: &str) -> Result<(), Error> {
        self.write_guard()?;
        if !matches!(mode, "light" | "fallback" | "off") { return Err(Error::InvalidInput); }
        self.put_meta("discovery.live.curated_mode", mode)
    }

    #[cfg(test)]
    pub fn conn(&self) -> &Connection { &self.conn }
}

fn track_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Track> {
    let source_id: String = r.get(1)?;
    Ok(Track {
        key: TrackKey { provider: r.get(0)?, source_id },
        title: r.get(2)?,
        artist: r.get(3)?,
        cover: r.get(4)?,
        album: r.get(5)?,
        duration_ms: r.get::<_, Option<i64>>(6)?.map(|ms| ms.max(0) as u64),
    })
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

/// 写入或刷新资源元数据，返回内部 track_id。
fn upsert_track(conn: &Connection, track: &Track) -> Result<i64, Error> {
    if track.key.provider.is_empty() || track.key.source_id.is_empty() {
        return Err(Error::Internal("资源身份不能为空".into()));
    }
    conn.query_row(
        "INSERT INTO tracks(provider_id,source_id,title,artist,cover,album_name,duration_ms) VALUES(?1,?2,?3,?4,?5,?6,?7)
         ON CONFLICT(provider_id,source_id) DO UPDATE SET title=excluded.title, artist=excluded.artist,
            cover=COALESCE(NULLIF(excluded.cover,''),tracks.cover),
            album_name=COALESCE(excluded.album_name,tracks.album_name),
            duration_ms=COALESCE(excluded.duration_ms,tracks.duration_ms)
         RETURNING id",
        params![track.key.provider, track.key.source_id, track.title, track.artist, track.cover, track.album,
            track.duration_ms.map(|ms| ms as i64)],
        |r| r.get(0),
    )
    .map_err(|e| Error::Storage(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::ids;

    fn bili(n: u64) -> Track {
        Track {
            key: TrackKey::new(ids::BILIBILI, format!("BV{n:010}:{n}")),
            title: format!("曲{n}"), artist: "UP".into(), cover: "https://img/cover.jpg".into(), album: None, duration_ms: None,
        }
    }
    fn other(provider: &str, id: &str) -> Track {
        Track { key: TrackKey::new(provider, id), ..bili(1) }
    }
    fn item(n: u64) -> QueueItem { QueueItem { entry_id: n, track: bili(n) } }

    #[test]
    fn migration_is_idempotent_and_versioned() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(store.user_version().unwrap(), 4);
        assert_eq!(store.migrate(None).unwrap(), None);
        assert_eq!(store.user_version().unwrap(), 4);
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

        let first = Track { title: "First".into(), artist: "Artist".into(), cover: "cover-1".into(), ..bili(1) };
        let second = Track { title: "Second".into(), artist: "Artist".into(), cover: "cover-2".into(), ..bili(2) };
        let store = Store::open(&path).unwrap();
        // 旧库升级前生成可恢复的 V1 备份。
        assert_eq!(store.backup().map(|b| (b.from_version, b.path.exists())), Some((1, true)));
        assert_eq!(store.user_version().unwrap(), 4);
        for _ in 0..2 {
            let store = Store::open(&path).unwrap();
            assert_eq!(store.user_version().unwrap(), 4);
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
        let store = Store::with_conn(conn, None).unwrap();
        let rows = store.favorites().unwrap();
        assert_eq!(store.user_version().unwrap(), 4);
        let shape = |row: &Track| (row.key.source_id.clone(), row.title.clone(), row.artist.clone(), row.cover.clone());
        assert_eq!(rows.iter().map(shape).collect::<Vec<_>>(),
                   vec![("BV0000000002:0".into(), "第二首".into(), "UP".into(), "cover-2".into()),
                        ("BV0000000001:0".into(), "第一首".into(), "UP".into(), "cover-1".into())]);
    }

    fn cid_key(n: u64) -> TrackKey {
        TrackKey::new(ids::BILIBILI, format!("BV{n:010}:0"))
    }

    /// 真实数据库的形状：789 条队列只对应 564 个不同资源，重复出现的条目必须全部保留。
    #[test]
    fn v3_upgrade_keeps_every_queue_position_including_duplicates_and_standalone_favorites() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DATABASE_NAME);
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(SCHEMA_V1).unwrap();
        conn.execute_batch(SCHEMA_V2).unwrap();
        conn.execute_batch(SCHEMA_V3).unwrap();
        conn.execute_batch("PRAGMA user_version = 3;
            INSERT INTO tracks VALUES ('BV0000000001', 1, 1, '甲', 'UP', 'c1'), ('BV0000000002', 2, 1, '乙', 'UP', 'c2');
            INSERT INTO queue_items VALUES (0, 'BV0000000001', 1), (1, 'BV0000000001', 1), (2, 'BV0000000002', 2), (3, 'BV0000000001', 1);
            INSERT INTO playlists VALUES (3, '列表');
            INSERT INTO playlist_items VALUES (3, 'BV0000000002', 2, 0), (3, 'BV0000000009', 9, 1);
            INSERT INTO favorites VALUES ('BV0000000003', 0, '独立收藏', '作者', 'c3', 0), ('BV0000000001', 1, '甲', 'UP', 'c1', 1);
            INSERT INTO meta VALUES ('current_index', '2'), ('progress_ms', '777'), ('first-part:BV0000000003', '55'), ('next_entry', '12'), ('next_session', '9');")
            .unwrap();
        drop(conn);

        let store = Store::open(&path).unwrap();
        assert_eq!(store.backup().map(|b| b.from_version), Some(3));
        let snap = store.restore().unwrap();
        let keys: Vec<&str> = snap.queue.iter().map(|t| t.key.source_id.as_str()).collect();
        assert_eq!(keys, ["BV0000000001:1", "BV0000000001:1", "BV0000000002:2", "BV0000000001:1"], "重复条目按原位置保留");
        assert_eq!((snap.current_index, snap.progress_ms, snap.next_entry, snap.next_session), (Some(2), 777, 12, 9));
        assert_eq!(store.first_part("BV0000000003"), Some(55), "B 站第一 P 缓存原样保留");
        let favorites = store.favorites().unwrap();
        assert_eq!(favorites.iter().map(|t| t.key.source_id.as_str()).collect::<Vec<_>>(), ["BV0000000003:0", "BV0000000001:1"]);
        assert_eq!(favorites[0].title, "独立收藏", "不在 tracks 里的收藏连同元数据一起迁移");
        let lists = store.playlists().unwrap();
        assert_eq!(lists, vec![Playlist { id: 3, name: "列表".into(), count: 2 }]);
        let tracks = store.playlist_tracks(3).unwrap();
        assert_eq!(tracks[0].title, "乙");
        assert_eq!(tracks[1].title, "本地曲目 BV0000000009", "孤立引用补占位资源，不丢条目");
        // 独立收藏与孤立引用补齐后，资源表多于原来的 2 条。
        let count: i64 = store.conn().query_row("SELECT COUNT(*) FROM tracks", [], |r| r.get(0)).unwrap();
        assert_eq!(count, 4);
        let fk: i64 = store.conn().query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| r.get(0)).unwrap();
        assert_eq!(fk, 0);
    }

    #[test]
    fn rejects_future_version_without_touching_data() {
        let store = Store::open_in_memory().unwrap();
        store.conn().execute_batch("PRAGMA user_version = 99;").unwrap();
        assert!(matches!(store.migrate(None), Err(Error::Storage(_))));
    }

    /// 迁移中途失败：整个事务回滚，旧表原样保留，旧版本程序仍可打开；升级前备份照常保留。
    #[test]
    fn migration_failure_rolls_back_and_keeps_the_old_schema() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DATABASE_NAME);
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(SCHEMA_V1).unwrap();
        conn.execute_batch(SCHEMA_V2).unwrap();
        conn.execute_batch(SCHEMA_V3).unwrap();
        conn.execute_batch("PRAGMA user_version = 3;
            INSERT INTO tracks VALUES ('BV0000000001', 1, 1, '甲', 'UP', 'c1');
            INSERT INTO queue_items VALUES (0, 'BV0000000001', 1), (1, 'BV0000000002', 2);
            INSERT INTO meta VALUES ('progress_ms', '5');
            -- 预先占住迁移途中才会创建的表名：资源与队列搬完后，建收藏表这一步失败。
            CREATE TABLE favorites_v4 (x INTEGER);")
            .unwrap();
        drop(conn);
        assert!(matches!(Store::open(&path), Err(Error::Storage(_))));
        let conn = Connection::open(&path).unwrap();
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(version, 3, "版本号随事务一起回滚");
        let queue: i64 = conn.query_row("SELECT COUNT(*) FROM queue_items", [], |r| r.get(0)).unwrap();
        assert_eq!(queue, 2);
        let cols: Vec<String> = conn.prepare("PRAGMA table_info(tracks)").unwrap().query_map([], |r| r.get(1)).unwrap().map(|r| r.unwrap()).collect();
        assert_eq!(cols[0], "bvid", "旧资源表原样保留");
        let leftover: i64 = conn.query_row("SELECT COUNT(*) FROM sqlite_master WHERE name IN ('tracks_v4', 'queue_items_v4', 'playlist_items_v4')", [], |r| r.get(0)).unwrap();
        assert_eq!(leftover, 0, "中途建出的新表随事务回滚");
        let progress: String = conn.query_row("SELECT value FROM meta WHERE key='progress_ms'", [], |r| r.get(0)).unwrap();
        assert_eq!(progress, "5");
        let backup = dir.path().join("musea.v3.bak");
        assert!(backup.exists());
        let original = std::fs::read(&backup).unwrap();
        conn.execute("UPDATE meta SET value='22' WHERE key='progress_ms'", []).unwrap();
        assert!(Store::open(&path).is_err());
        assert_eq!(std::fs::read(backup).unwrap(), original, "重试不得覆盖上次备份");
    }

    #[test]
    fn resolving_legacy_favorite_preserves_earliest_position() {
        let store = Store::open_in_memory().unwrap();
        let mut legacy = bili(1);
        legacy.key.source_id = "BV0000000001:0".into();
        for track in [legacy, bili(2), bili(1)] { store.add_favorite(&track).unwrap(); }
        store.remember_first_part("BV0000000001", 1).unwrap();
        assert_eq!(store.favorites().unwrap(), vec![bili(1), bili(2)]);
    }

    #[test]
    fn favorites_upsert_keep_order_and_remove() {
        let store = Store::open_in_memory().unwrap();
        let part = bili(2);
        let sibling = Track { key: TrackKey::new(ids::BILIBILI, "BV0000000002:18446744073709551615"), ..part.clone() };
        let legacy = Track { key: cid_key(2), ..part.clone() };
        for row in [&part, &sibling, &legacy] {
            store.add_favorite(row).unwrap();
        }
        let updated = Track { title: "新版标题".into(), ..part.clone() };
        store.add_favorite(&updated).unwrap();
        assert_eq!(store.favorites().unwrap(), vec![updated.clone(), sibling.clone(), legacy]);
        assert!(store.is_favorite(&part.key).unwrap());
        assert!(!store.is_favorite(&TrackKey::new(ids::BILIBILI, "BV0000000002:1")).unwrap());
        store.remove_favorite(&part.key).unwrap();
        assert!(!store.is_favorite(&part.key).unwrap());
        assert!(store.is_favorite(&sibling.key).unwrap());
        assert_eq!(store.favorites().unwrap().len(), 2);
        store.set_fail_writes(true);
        assert!(store.add_favorite(&part).is_err());
        assert!(store.remove_favorite(&sibling.key).is_err());
        assert!(!store.is_favorite(&part.key).unwrap());
        assert!(store.is_favorite(&sibling.key).unwrap());
    }

    /// 不同平台相同字符串 ID 是不同资源，收藏互不影响。
    #[test]
    fn same_string_id_from_different_providers_is_not_the_same_track() {
        let store = Store::open_in_memory().unwrap();
        let netease = other(ids::NETEASE, "123");
        let qq = other(ids::QQMUSIC, "123");
        store.add_favorite(&netease).unwrap();
        store.add_favorite(&qq).unwrap();
        assert_eq!(store.favorites().unwrap().len(), 2);
        store.remove_favorite(&netease.key).unwrap();
        let left = store.favorites().unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].key.provider, ids::QQMUSIC);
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
        assert!(!cols.iter().any(|c| c.contains("url")));
        let ids: Vec<String> = store.conn().prepare("SELECT source_id FROM tracks").unwrap().query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect();
        assert!(ids.iter().all(|id| !id.contains("://")), "资源 ID 不能是播放地址");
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
        assert_eq!(restored.queue, vec![bili(1), bili(2)]);
        assert_eq!((restored.current_index, restored.progress_ms, restored.next_session), (Some(1), 0, 3));
    }

    /// 写库失败注入：save_queue 与歌单写入都返回错误，磁盘状态保持原样。
    #[test]
    fn injected_write_failure_reports_error_without_changes() {
        let store = Store::open_in_memory().unwrap();
        store.set_fail_writes(true);
        assert!(store.save_queue(&[item(1)], Some(0), 2, 2, None).is_err());
        assert!(store.save_playlist("歌单", &[bili(1)]).is_err());
        assert!(store.set_progress(1000).is_err());
        store.set_fail_writes(false);
        assert!(store.save_queue(&[item(1)], Some(0), 2, 2, None).is_ok());
    }

    #[test]
    fn playlist_crud_deduplicates_tracks() {
        let store = Store::open_in_memory().unwrap();
        let id = store.save_playlist("我喜欢的", &[bili(1), bili(1), bili(2)]).unwrap();
        let lists = store.playlists().unwrap();
        assert_eq!(lists.len(), 1);
        assert_eq!(lists[0].count, 2);
        let tracks = store.playlist_tracks(id).unwrap();
        assert_eq!(tracks.iter().map(|t| t.key.source_id.as_str()).collect::<Vec<_>>(), ["BV0000000001:1", "BV0000000002:2"]);
        // 同一歌单里混合来源：不同平台同 ID 不冲突。
        let mixed = store.save_playlist("混合", &[other(ids::NETEASE, "7"), other(ids::QQMUSIC, "7")]).unwrap();
        assert_eq!(store.playlist_tracks(mixed).unwrap().len(), 2);
        store.delete_playlist(id).unwrap();
        let left: i64 = store.conn().query_row("SELECT COUNT(*) FROM playlist_items WHERE playlist_id=?1", params![id], |r| r.get(0)).unwrap();
        assert_eq!(left, 0, "外键级联删除歌单条目");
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

    #[test]
    fn recent_keeps_last_played_per_track_newest_first() {
        let store = Store::open_in_memory().unwrap();
        assert!(store.recent(10).unwrap().is_empty());
        store.note_played(&bili(1)).unwrap();
        store.note_played(&bili(2)).unwrap();
        store.note_played(&bili(1)).unwrap();
        let recent = store.recent(10).unwrap();
        assert_eq!(recent.iter().map(|t| t.key.source_id.as_str()).collect::<Vec<_>>(), ["BV0000000001:1", "BV0000000002:2"], "同一资源只保留一次并按最后播放排序");
        assert_eq!(store.recent(1).unwrap().len(), 1);
    }

    /// 真实数据库副本的升级验证（不直接碰唯一的个人库）：
    /// `MUSEA_REAL_DB=~/Library/Application\ Support/Musea/data/musea.db cargo test real_database -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_database_copy_upgrades_without_losing_a_single_queue_position() {
        let Ok(source) = std::env::var("MUSEA_REAL_DB") else { return };
        let dir = tempfile::tempdir().unwrap();
        let copy = dir.path().join(DATABASE_NAME);
        Connection::open_with_flags(&source, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap()
            .execute("VACUUM INTO ?1", params![copy.to_string_lossy()]).unwrap();
        let (old_order, current_index, progress) = {
            let conn = Connection::open(&copy).unwrap();
            let mut stmt = conn.prepare("SELECT bvid || ':' || cid FROM queue_items ORDER BY position").unwrap();
            let keys = stmt.query_map([], |r| r.get::<_, String>(0)).unwrap().collect::<Result<Vec<_>, _>>().unwrap();
            let meta = |key: &str| conn.query_row("SELECT value FROM meta WHERE key=?1", [key], |r| r.get::<_,String>(0)).optional().unwrap();
            (keys, meta("current_index").unwrap_or_default(), meta("progress_ms").unwrap_or_default())
        };
        let store = Store::open(&copy).unwrap();
        assert_eq!(store.user_version().unwrap(), 4);
        assert_eq!(store.backup().map(|b| b.from_version), Some(3));
        let snap = store.restore().unwrap();
        assert_eq!(snap.queue.len(), old_order.len(), "队列条目一条不少");
        let resources: i64 = store.conn().query_row("SELECT COUNT(*) FROM tracks", [], |r| r.get(0)).unwrap();
        assert!(resources >= old_order.iter().collect::<std::collections::HashSet<_>>().len() as i64);
        assert_eq!(snap.current_index.map(|i| i.to_string()).unwrap_or_default(), current_index);
        assert_eq!(snap.progress_ms.to_string(), progress);
        assert!(snap.queue.iter().map(|t| &t.key.source_id).eq(old_order.iter()));
        assert!(snap.queue.iter().all(|t| t.key.provider == ids::BILIBILI), "旧库全部是 B 站资源");
        let violations: i64 = store.conn().query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| r.get(0)).unwrap();
        assert_eq!(violations, 0);
        // 再开一次：不重复迁移，不再生成新备份。
        let again = Store::open(&copy).unwrap();
        assert!(again.backup().is_none());
        println!("已核对 {} 个队列位置、{} 个资源及进度", snap.queue.len(), resources);
    }

    #[test]
    fn provider_settings_default_to_enabled_and_persist() {
        let store = Store::open_in_memory().unwrap();
        for id in [ids::BILIBILI, ids::QQMUSIC, ids::NETEASE] {
            assert!(store.provider_enabled(id).unwrap());
        }
        store.set_provider_enabled(ids::QQMUSIC, false).unwrap();
        assert!(!store.provider_enabled(ids::QQMUSIC).unwrap());
        assert!(store.provider_enabled(ids::NETEASE).unwrap());
        assert_eq!(store.preferred_name_provider().unwrap(), "");
        store.set_preferred_name_provider(ids::NETEASE).unwrap();
        assert_eq!(store.preferred_name_provider().unwrap(), ids::NETEASE);
        store.set_curated_mode("off").unwrap();
        assert_eq!(store.curated_mode().unwrap(), "off");
    }
}
