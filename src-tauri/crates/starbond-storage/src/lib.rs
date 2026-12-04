use anyhow::{Context, Result};
use parking_lot::Mutex;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use starbond_domain::{
    AccountProfile, LOCAL_ACCOUNT_HASH, PointCompletionKind, PointProgressRecord, REWARD_GOAL,
    ScanRunSummary, StarbondStatus, StoredChipoProgress,
};
use std::collections::HashMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedEntryRecord {
    pub species_id: String,
    pub status: StarbondStatus,
    pub remaining: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoPointEntry {
    pub id: i64,
    pub account_hash: String,
    pub map_id: String,
    pub point_key: String,
    pub previous_status: PointCompletionKind,
    pub label: String,
    pub is_automatic: bool,
}

pub struct AtlasStore {
    conn: Mutex<Connection>,
}

impl AtlasStore {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path).with_context(|| format!("无法打开数据库: {:?}", path))?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.init_schema()?;
        Ok(store)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.init_schema()?;
        Ok(store)
    }

    fn init_schema(&self) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;
            PRAGMA synchronous = NORMAL;

            CREATE TABLE IF NOT EXISTS accounts (
                account_hash TEXT PRIMARY KEY,
                alias TEXT,
                star_level INTEGER,
                home_level INTEGER,
                main_story_title TEXT,
                main_story_objective TEXT,
                main_story_image BLOB,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS point_progress (
                account_hash TEXT NOT NULL,
                map_id TEXT NOT NULL,
                point_key TEXT NOT NULL,
                status TEXT NOT NULL,
                ignore_auto_complete INTEGER NOT NULL DEFAULT 0,
                is_aerial INTEGER NOT NULL DEFAULT 0,
                custom_label TEXT,
                custom_x REAL,
                custom_y REAL,
                custom_angle REAL,
                custom_scale REAL,
                custom_template BLOB,
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (account_hash, map_id, point_key)
            );

            CREATE TABLE IF NOT EXISTS chipo_progress (
                account_hash TEXT NOT NULL,
                species_id TEXT NOT NULL,
                scan_status TEXT,
                scan_remaining INTEGER,
                scan_updated_at INTEGER,
                live_remaining INTEGER,
                live_updated_at INTEGER,
                manual_caught INTEGER,
                is_favorite INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (account_hash, species_id)
            );

            CREATE TABLE IF NOT EXISTS scan_runs (
                run_id TEXT PRIMARY KEY,
                account_hash TEXT,
                is_supplement INTEGER NOT NULL,
                is_complete INTEGER NOT NULL,
                confirmed_count INTEGER NOT NULL,
                total_count INTEGER NOT NULL,
                elapsed_ms INTEGER NOT NULL,
                records_json TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS undo_log (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                account_hash TEXT NOT NULL,
                map_id TEXT NOT NULL,
                point_key TEXT NOT NULL,
                previous_status TEXT NOT NULL,
                label TEXT NOT NULL,
                is_automatic INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value_json TEXT NOT NULL
            );
            "#,
        )?;
        // Ensure default local account row exists
        conn.execute(
            "INSERT OR IGNORE INTO accounts (account_hash, alias, updated_at) VALUES (?1, '本地探索档', ?2)",
            params![LOCAL_ACCOUNT_HASH, now_ms()],
        )?;
        Ok(())
    }

    pub fn ensure_account(&self, account_hash: &str) -> Result<AccountProfile> {
        let conn = self.conn.lock();
        let now = now_ms();
        conn.execute(
            "INSERT OR IGNORE INTO accounts (account_hash, updated_at) VALUES (?1, ?2)",
            params![account_hash, now],
        )?;
        Self::read_account_inner(&conn, account_hash)?
            .ok_or_else(|| anyhow::anyhow!("无法读取账号档案"))
    }

    fn read_account_inner(conn: &Connection, account_hash: &str) -> Result<Option<AccountProfile>> {
        conn.query_row(
            "SELECT account_hash, alias, star_level, home_level, main_story_title, main_story_objective,
                    CASE WHEN main_story_image IS NOT NULL THEN 1 ELSE 0 END, updated_at
             FROM accounts WHERE account_hash = ?1",
            params![account_hash],
            |row| {
                Ok(AccountProfile {
                    account_hash: row.get(0)?,
                    alias: row.get(1)?,
                    star_level: row.get(2)?,
                    home_level: row.get(3)?,
                    main_story_title: row.get(4)?,
                    main_story_objective: row.get(5)?,
                    has_story_image: row.get::<_, i32>(6)? != 0,
                    updated_at: row.get(7)?,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn get_account(&self, account_hash: &str) -> Result<AccountProfile> {
        self.ensure_account(account_hash)
    }

    pub fn list_accounts(&self) -> Result<Vec<AccountProfile>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT account_hash, alias, star_level, home_level, main_story_title, main_story_objective,
                    CASE WHEN main_story_image IS NOT NULL THEN 1 ELSE 0 END, updated_at
             FROM accounts ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(AccountProfile {
                account_hash: row.get(0)?,
                alias: row.get(1)?,
                star_level: row.get(2)?,
                home_level: row.get(3)?,
                main_story_title: row.get(4)?,
                main_story_objective: row.get(5)?,
                has_story_image: row.get::<_, i32>(6)? != 0,
                updated_at: row.get(7)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn latest_verified_account(&self) -> Result<Option<String>> {
        let conn = self.conn.lock();
        conn.query_row(
            "SELECT account_hash FROM accounts
             WHERE account_hash != ?1 AND TRIM(account_hash) != ''
             ORDER BY updated_at DESC LIMIT 1",
            params![LOCAL_ACCOUNT_HASH],
            |row| row.get(0),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn update_account_info(
        &self,
        account_hash: &str,
        star_level: Option<i32>,
        home_level: Option<i32>,
        story_title: Option<&str>,
        story_objective: Option<&str>,
        story_image: Option<&[u8]>,
    ) -> Result<AccountProfile> {
        let conn = self.conn.lock();
        let now = now_ms();
        conn.execute(
            "INSERT OR IGNORE INTO accounts (account_hash, updated_at) VALUES (?1, ?2)",
            params![account_hash, now],
        )?;
        if let Some(v) = star_level {
            conn.execute(
                "UPDATE accounts SET star_level = ?1, updated_at = ?2 WHERE account_hash = ?3",
                params![v, now, account_hash],
            )?;
        }
        if let Some(v) = home_level {
            conn.execute(
                "UPDATE accounts SET home_level = ?1, updated_at = ?2 WHERE account_hash = ?3",
                params![v, now, account_hash],
            )?;
        }
        if let Some(title) = story_title {
            conn.execute(
                "UPDATE accounts SET main_story_title = ?1, updated_at = ?2 WHERE account_hash = ?3",
                params![title, now, account_hash],
            )?;
        }
        if let Some(obj) = story_objective {
            conn.execute(
                "UPDATE accounts SET main_story_objective = ?1, updated_at = ?2 WHERE account_hash = ?3",
                params![obj, now, account_hash],
            )?;
        }
        if let Some(img) = story_image {
            conn.execute(
                "UPDATE accounts SET main_story_image = ?1, updated_at = ?2 WHERE account_hash = ?3",
                params![img, now, account_hash],
            )?;
        }
        Self::read_account_inner(&conn, account_hash)?
            .ok_or_else(|| anyhow::anyhow!("更新后无法读取账号"))
    }

    pub fn get_story_image(&self, account_hash: &str) -> Result<Option<Vec<u8>>> {
        let conn = self.conn.lock();
        conn.query_row(
            "SELECT main_story_image FROM accounts WHERE account_hash = ?1",
            params![account_hash],
            |row| row.get(0),
        )
        .optional()
        .map(|o| o.flatten())
        .map_err(Into::into)
    }

    // ---- Point progress (Encounters / Collectibles / Aerial / Custom Points) ----

    fn status_to_str(status: PointCompletionKind) -> &'static str {
        match status {
            PointCompletionKind::Uncompleted => "uncompleted",
            PointCompletionKind::Manual => "manual",
            PointCompletionKind::Automatic => "automatic",
            PointCompletionKind::WikiImport => "wiki_import",
        }
    }

    fn str_to_status(s: &str) -> PointCompletionKind {
        match s {
            "manual" => PointCompletionKind::Manual,
            "automatic" => PointCompletionKind::Automatic,
            "wiki_import" => PointCompletionKind::WikiImport,
            _ => PointCompletionKind::Uncompleted,
        }
    }

    pub fn list_point_progress(
        &self,
        account_hash: &str,
        map_id: &str,
    ) -> Result<Vec<PointProgressRecord>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT map_id, point_key, status, ignore_auto_complete, is_aerial,
                    custom_label, custom_x, custom_y, custom_angle, custom_scale, custom_template, updated_at
             FROM point_progress WHERE account_hash = ?1 AND map_id = ?2",
        )?;
        let rows = stmt.query_map(params![account_hash, map_id], |row| {
            let tpl: Option<Vec<u8>> = row.get(10)?;
            Ok(PointProgressRecord {
                map_id: row.get(0)?,
                point_key: row.get(1)?,
                status: Self::str_to_status(&row.get::<_, String>(2)?),
                ignore_auto_complete: row.get::<_, i32>(3)? != 0,
                is_aerial: row.get::<_, i32>(4)? != 0,
                custom_label: row.get(5)?,
                custom_x: row.get(6)?,
                custom_y: row.get(7)?,
                custom_angle: row.get(8)?,
                custom_scale: row.get(9)?,
                custom_template_b64: tpl.map(|b| base64::Engine::encode(&base64::engine::general_purpose::STANDARD, b)),
                updated_at: row.get(11)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn set_point_status(
        &self,
        account_hash: &str,
        map_id: &str,
        point_key: &str,
        new_status: PointCompletionKind,
        label: &str,
        record_undo: bool,
    ) -> Result<Option<UndoPointEntry>> {
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        let now = now_ms();

        let prev: Option<String> = tx
            .query_row(
                "SELECT status FROM point_progress WHERE account_hash = ?1 AND map_id = ?2 AND point_key = ?3",
                params![account_hash, map_id, point_key],
                |row| row.get(0),
            )
            .optional()?;
        let previous_status = prev
            .as_deref()
            .map(Self::str_to_status)
            .unwrap_or(PointCompletionKind::Uncompleted);

        tx.execute(
            "INSERT INTO point_progress (account_hash, map_id, point_key, status, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(account_hash, map_id, point_key)
             DO UPDATE SET status = excluded.status, updated_at = excluded.updated_at",
            params![account_hash, map_id, point_key, Self::status_to_str(new_status), now],
        )?;

        let undo_entry = if record_undo && previous_status != new_status {
            let is_auto = new_status == PointCompletionKind::Automatic;
            tx.execute(
                "INSERT INTO undo_log (account_hash, map_id, point_key, previous_status, label, is_automatic, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    account_hash,
                    map_id,
                    point_key,
                    Self::status_to_str(previous_status),
                    label,
                    if is_auto { 1 } else { 0 },
                    now
                ],
            )?;
            let id = tx.last_insert_rowid();
            Some(UndoPointEntry {
                id,
                account_hash: account_hash.to_string(),
                map_id: map_id.to_string(),
                point_key: point_key.to_string(),
                previous_status,
                label: label.to_string(),
                is_automatic: is_auto,
            })
        } else {
            None
        };

        tx.commit()?;
        Ok(undo_entry)
    }

    pub fn undo_last_point(&self, account_hash: &str, only_automatic: Option<bool>) -> Result<Option<UndoPointEntry>> {
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;

        let entry: Option<UndoPointEntry> = match only_automatic {
            Some(auto_flag) => tx
                .query_row(
                    "SELECT id, account_hash, map_id, point_key, previous_status, label, is_automatic
                     FROM undo_log WHERE account_hash = ?1 AND is_automatic = ?2 ORDER BY id DESC LIMIT 1",
                    params![account_hash, if auto_flag { 1 } else { 0 }],
                    |row| {
                        Ok(UndoPointEntry {
                            id: row.get(0)?,
                            account_hash: row.get(1)?,
                            map_id: row.get(2)?,
                            point_key: row.get(3)?,
                            previous_status: Self::str_to_status(&row.get::<_, String>(4)?),
                            label: row.get(5)?,
                            is_automatic: row.get::<_, i32>(6)? != 0,
                        })
                    },
                )
                .optional()?,
            None => tx
                .query_row(
                    "SELECT id, account_hash, map_id, point_key, previous_status, label, is_automatic
                     FROM undo_log WHERE account_hash = ?1 ORDER BY id DESC LIMIT 1",
                    params![account_hash],
                    |row| {
                        Ok(UndoPointEntry {
                            id: row.get(0)?,
                            account_hash: row.get(1)?,
                            map_id: row.get(2)?,
                            point_key: row.get(3)?,
                            previous_status: Self::str_to_status(&row.get::<_, String>(4)?),
                            label: row.get(5)?,
                            is_automatic: row.get::<_, i32>(6)? != 0,
                        })
                    },
                )
                .optional()?,
        };

        if let Some(ref e) = entry {
            let ignore_auto = if e.is_automatic { 1 } else { 0 };
            tx.execute(
                "UPDATE point_progress
                 SET status = ?1, ignore_auto_complete = MAX(ignore_auto_complete, ?2), updated_at = ?3
                 WHERE account_hash = ?4 AND map_id = ?5 AND point_key = ?6",
                params![
                    Self::status_to_str(e.previous_status),
                    ignore_auto,
                    now_ms(),
                    e.account_hash,
                    e.map_id,
                    e.point_key
                ],
            )?;
            tx.execute("DELETE FROM undo_log WHERE id = ?1", params![e.id])?;
        }
        tx.commit()?;
        Ok(entry)
    }

    pub fn restore_automatic_point(
        &self,
        account_hash: &str,
        map_id: &str,
        point_key: &str,
    ) -> Result<bool> {
        let conn = self.conn.lock();
        let changed = conn.execute(
            "UPDATE point_progress
             SET status = 'uncompleted', ignore_auto_complete = 1, updated_at = ?1
             WHERE account_hash = ?2 AND map_id = ?3 AND point_key = ?4 AND status = 'automatic'",
            params![now_ms(), account_hash, map_id, point_key],
        )?;
        Ok(changed > 0)
    }

    pub fn toggle_aerial(
        &self,
        account_hash: &str,
        map_id: &str,
        point_key: &str,
    ) -> Result<bool> {
        let conn = self.conn.lock();
        let now = now_ms();
        let current: i32 = conn
            .query_row(
                "SELECT is_aerial FROM point_progress WHERE account_hash = ?1 AND map_id = ?2 AND point_key = ?3",
                params![account_hash, map_id, point_key],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or(0);
        let next = if current == 0 { 1 } else { 0 };
        conn.execute(
            "INSERT INTO point_progress (account_hash, map_id, point_key, status, is_aerial, updated_at)
             VALUES (?1, ?2, ?3, 'uncompleted', ?4, ?5)
             ON CONFLICT(account_hash, map_id, point_key)
             DO UPDATE SET is_aerial = excluded.is_aerial, updated_at = excluded.updated_at",
            params![account_hash, map_id, point_key, next, now],
        )?;
        Ok(next != 0)
    }

    pub fn register_custom_point(
        &self,
        account_hash: &str,
        map_id: &str,
        point_key: &str,
        label: &str,
        x: f64,
        y: f64,
        angle: f64,
        scale: f64,
        template: &[u8],
    ) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO point_progress
             (account_hash, map_id, point_key, status, custom_label, custom_x, custom_y, custom_angle, custom_scale, custom_template, updated_at)
             VALUES (?1, ?2, ?3, 'uncompleted', ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(account_hash, map_id, point_key)
             DO UPDATE SET custom_label = excluded.custom_label, custom_x = excluded.custom_x,
                           custom_y = excluded.custom_y, custom_angle = excluded.custom_angle,
                           custom_scale = excluded.custom_scale, custom_template = excluded.custom_template,
                           updated_at = excluded.updated_at",
            params![account_hash, map_id, point_key, label, x, y, angle, scale, template, now_ms()],
        )?;
        Ok(())
    }

    pub fn import_wiki_completed(
        &self,
        account_hash: &str,
        maps: &HashMap<String, Vec<String>>,
    ) -> Result<usize> {
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        let now = now_ms();
        let mut inserted = 0usize;
        for (map_id, keys) in maps {
            for key in keys {
                let changed = tx.execute(
                    "INSERT INTO point_progress (account_hash, map_id, point_key, status, updated_at)
                     VALUES (?1, ?2, ?3, 'wiki_import', ?4)
                     ON CONFLICT(account_hash, map_id, point_key)
                     DO UPDATE SET status = CASE WHEN point_progress.status = 'uncompleted' THEN 'wiki_import' ELSE point_progress.status END,
                                   updated_at = excluded.updated_at",
                    params![account_hash, map_id, key, now],
                )?;
                if changed > 0 {
                    inserted += 1;
                }
            }
        }
        tx.commit()?;
        Ok(inserted)
    }

    // ---- Chipo starbond progress & favorites ----

    fn chipo_status_to_str(status: StarbondStatus) -> &'static str {
        match status {
            StarbondStatus::Undiscovered => "undiscovered",
            StarbondStatus::Remaining => "remaining",
            StarbondStatus::Completed => "completed",
            StarbondStatus::NoReward => "no_reward",
            StarbondStatus::Unknown => "unknown",
        }
    }

    fn str_to_chipo_status(s: &str) -> StarbondStatus {
        match s {
            "undiscovered" => StarbondStatus::Undiscovered,
            "remaining" => StarbondStatus::Remaining,
            "completed" => StarbondStatus::Completed,
            "no_reward" => StarbondStatus::NoReward,
            _ => StarbondStatus::Unknown,
        }
    }

    pub fn list_chipo_progress(
        &self,
        account_hash: &str,
    ) -> Result<HashMap<String, StoredChipoProgress>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT species_id, scan_status, scan_remaining, scan_updated_at,
                    live_remaining, live_updated_at, manual_caught, is_favorite
             FROM chipo_progress WHERE account_hash = ?1",
        )?;
        let rows = stmt.query_map(params![account_hash], |row| {
            let scan_str: Option<String> = row.get(1)?;
            Ok(StoredChipoProgress {
                species_id: row.get(0)?,
                scan_status: scan_str.as_deref().map(Self::str_to_chipo_status),
                scan_remaining: row.get(2)?,
                scan_updated_at: row.get(3)?,
                live_remaining: row.get(4)?,
                live_updated_at: row.get(5)?,
                manual_caught: row.get(6)?,
                is_favorite: row.get::<_, i32>(7)? != 0,
            })
        })?;
        let mut map = HashMap::new();
        for r in rows {
            let item = r?;
            map.insert(item.species_id.clone(), item);
        }
        Ok(map)
    }

    /// If a newly verified UID account has no scanned Chipo rows yet while `local` does,
    /// copy `local`'s Chipo progress into the verified account so prior scans never vanish.
    pub fn migrate_local_chipo_if_empty(&self, target_account: &str) -> Result<usize> {
        if target_account == LOCAL_ACCOUNT_HASH {
            return Ok(0);
        }
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        let existing_scans: i64 = tx.query_row(
            "SELECT COUNT(*) FROM chipo_progress WHERE account_hash = ?1 AND scan_status IS NOT NULL",
            params![target_account],
            |row| row.get(0),
        )?;
        if existing_scans > 0 {
            return Ok(0);
        }
        let now = now_ms();
        tx.execute(
            "INSERT OR IGNORE INTO accounts (account_hash, updated_at) VALUES (?1, ?2)",
            params![target_account, now],
        )?;
        let copied = tx.execute(
            "INSERT INTO chipo_progress
             (account_hash, species_id, scan_status, scan_remaining, scan_updated_at, live_remaining, live_updated_at, manual_caught, is_favorite)
             SELECT ?1, species_id, scan_status, scan_remaining, scan_updated_at, live_remaining, live_updated_at, manual_caught, is_favorite
             FROM chipo_progress WHERE account_hash = ?2
             ON CONFLICT(account_hash, species_id) DO UPDATE SET
               scan_status = COALESCE(chipo_progress.scan_status, excluded.scan_status),
               scan_remaining = COALESCE(chipo_progress.scan_remaining, excluded.scan_remaining),
               scan_updated_at = COALESCE(chipo_progress.scan_updated_at, excluded.scan_updated_at),
               is_favorite = MAX(chipo_progress.is_favorite, excluded.is_favorite)",
            params![target_account, LOCAL_ACCOUNT_HASH],
        )?;
        tx.commit()?;
        Ok(copied)
    }

    pub fn set_manual_chipo_caught(
        &self,
        account_hash: &str,
        species_id: &str,
        caught: Option<i32>,
    ) -> Result<()> {
        if let Some(c) = caught {
            if !(0..=REWARD_GOAL).contains(&c) {
                anyhow::bail!("已计星结次数超出范围: {c}");
            }
        }
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO chipo_progress (account_hash, species_id, manual_caught)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(account_hash, species_id)
             DO UPDATE SET manual_caught = excluded.manual_caught",
            params![account_hash, species_id, caught],
        )?;
        Ok(())
    }

    pub fn record_live_chipo_reward(
        &self,
        account_hash: &str,
        species_id: &str,
        remaining: i32,
    ) -> Result<bool> {
        if !(0..REWARD_GOAL).contains(&remaining) {
            return Ok(false);
        }
        let conn = self.conn.lock();
        let current: Option<i32> = conn
            .query_row(
                "SELECT live_remaining FROM chipo_progress WHERE account_hash = ?1 AND species_id = ?2",
                params![account_hash, species_id],
                |row| row.get(0),
            )
            .optional()?
            .flatten();
        if let Some(cur) = current {
            if remaining >= cur {
                return Ok(false);
            }
        }
        let now = now_ms();
        conn.execute(
            "INSERT INTO chipo_progress (account_hash, species_id, live_remaining, live_updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(account_hash, species_id)
             DO UPDATE SET live_remaining = excluded.live_remaining, live_updated_at = excluded.live_updated_at",
            params![account_hash, species_id, remaining, now],
        )?;
        Ok(true)
    }

    pub fn toggle_favorite_chipo(&self, account_hash: &str, species_id: &str) -> Result<bool> {
        let conn = self.conn.lock();
        let cur: i32 = conn
            .query_row(
                "SELECT is_favorite FROM chipo_progress WHERE account_hash = ?1 AND species_id = ?2",
                params![account_hash, species_id],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or(0);
        let next = if cur == 0 { 1 } else { 0 };
        conn.execute(
            "INSERT INTO chipo_progress (account_hash, species_id, is_favorite)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(account_hash, species_id)
             DO UPDATE SET is_favorite = excluded.is_favorite",
            params![account_hash, species_id, next],
        )?;
        Ok(next != 0)
    }

    pub fn save_scan_run(
        &self,
        account_hash: Option<&str>,
        apply_to_account: bool,
        is_supplement: bool,
        is_complete: bool,
        total_count: i32,
        elapsed_ms: i64,
        records: &[ScannedEntryRecord],
    ) -> Result<ScanRunSummary> {
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        let run_id = Uuid::new_v4().to_string();
        let now = now_ms();
        let json = serde_json::to_string(records)?;

        tx.execute(
            "INSERT INTO scan_runs (run_id, account_hash, is_supplement, is_complete, confirmed_count, total_count, elapsed_ms, records_json, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                run_id,
                account_hash,
                if is_supplement { 1 } else { 0 },
                if is_complete { 1 } else { 0 },
                records.len() as i32,
                total_count,
                elapsed_ms,
                json,
                now
            ],
        )?;

        if apply_to_account {
            let target_account = account_hash.unwrap_or(LOCAL_ACCOUNT_HASH);
            tx.execute(
                "INSERT OR IGNORE INTO accounts (account_hash, updated_at) VALUES (?1, ?2)",
                params![target_account, now],
            )?;
            for r in records {
                tx.execute(
                    "INSERT INTO chipo_progress (account_hash, species_id, scan_status, scan_remaining, scan_updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT(account_hash, species_id)
                     DO UPDATE SET scan_status = excluded.scan_status,
                                   scan_remaining = excluded.scan_remaining,
                                   scan_updated_at = excluded.scan_updated_at,
                                   live_remaining = NULL,
                                   live_updated_at = NULL,
                                   manual_caught = NULL",
                    params![
                        target_account,
                        r.species_id,
                        Self::chipo_status_to_str(r.status),
                        r.remaining,
                        now
                    ],
                )?;
            }
        }

        tx.commit()?;
        Ok(ScanRunSummary {
            run_id,
            account_hash: account_hash.map(str::to_string),
            is_supplement,
            is_complete,
            confirmed_count: records.len() as i32,
            total_count,
            elapsed_ms,
            created_at: now,
        })
    }

    pub fn list_scan_runs(&self, limit: i32) -> Result<Vec<ScanRunSummary>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT run_id, account_hash, is_supplement, is_complete, confirmed_count, total_count, elapsed_ms, created_at
             FROM scan_runs ORDER BY created_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], |row| {
            Ok(ScanRunSummary {
                run_id: row.get(0)?,
                account_hash: row.get(1)?,
                is_supplement: row.get::<_, i32>(2)? != 0,
                is_complete: row.get::<_, i32>(3)? != 0,
                confirmed_count: row.get(4)?,
                total_count: row.get(5)?,
                elapsed_ms: row.get(6)?,
                created_at: row.get(7)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn get_scan_run_records(&self, run_id: &str) -> Result<Vec<ScannedEntryRecord>> {
        let conn = self.conn.lock();
        let json: String = conn.query_row(
            "SELECT records_json FROM scan_runs WHERE run_id = ?1",
            params![run_id],
            |row| row.get(0),
        )?;
        Ok(serde_json::from_str(&json)?)
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        let conn = self.conn.lock();
        conn.query_row(
            "SELECT value_json FROM settings WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn set_setting(&self, key: &str, value_json: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO settings (key, value_json) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
            params![key, value_json],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn point_completion_and_undo_flow() {
        let store = AtlasStore::open_in_memory().unwrap();
        let undo = store
            .set_point_status(
                LOCAL_ACCOUNT_HASH,
                "tc-100000",
                "worldmap_100.json:400248",
                PointCompletionKind::Automatic,
                "花苞",
                true,
            )
            .unwrap();
        assert!(undo.is_some());

        let list = store
            .list_point_progress(LOCAL_ACCOUNT_HASH, "tc-100000")
            .unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].status, PointCompletionKind::Automatic);
        assert!(!list[0].ignore_auto_complete);

        let undone = store.undo_last_point(LOCAL_ACCOUNT_HASH, Some(true)).unwrap();
        assert!(undone.is_some());

        let list2 = store
            .list_point_progress(LOCAL_ACCOUNT_HASH, "tc-100000")
            .unwrap();
        assert_eq!(list2[0].status, PointCompletionKind::Uncompleted);
        assert!(list2[0].ignore_auto_complete);
    }

    #[test]
    fn chipo_live_reward_and_scan_reconcile() {
        let store = AtlasStore::open_in_memory().unwrap();
        assert!(store.record_live_chipo_reward(LOCAL_ACCOUNT_HASH, "500023", 3).unwrap());
        // Cannot regress live remaining upward
        assert!(!store.record_live_chipo_reward(LOCAL_ACCOUNT_HASH, "500023", 4).unwrap());
        assert!(store.record_live_chipo_reward(LOCAL_ACCOUNT_HASH, "500023", 2).unwrap());

        store
            .save_scan_run(
                Some(LOCAL_ACCOUNT_HASH),
                true,
                false,
                true,
                215,
                12000,
                &[ScannedEntryRecord {
                    species_id: "500023".into(),
                    status: StarbondStatus::Remaining,
                    remaining: Some(1),
                }],
            )
            .unwrap();
        let progress = store.list_chipo_progress(LOCAL_ACCOUNT_HASH).unwrap();
        let p = progress.get("500023").unwrap();
        assert_eq!(p.scan_remaining, Some(1));
        assert_eq!(p.live_remaining, None);
    }

    #[test]
    fn migrate_local_chipo_preserves_scans_on_uid_verify() {
        let store = AtlasStore::open_in_memory().unwrap();
        store
            .save_scan_run(
                Some(LOCAL_ACCOUNT_HASH),
                true,
                false,
                true,
                215,
                9000,
                &[ScannedEntryRecord {
                    species_id: "500897".into(),
                    status: StarbondStatus::Remaining,
                    remaining: Some(3),
                }],
            )
            .unwrap();
        let uid = "575AF866358EE6B5EC39D54B39FCF33888A5F377AA8EDD0D16358854C98E7AFA";
        let copied = store.migrate_local_chipo_if_empty(uid).unwrap();
        assert_eq!(copied, 1);
        let migrated = store.list_chipo_progress(uid).unwrap();
        assert_eq!(migrated.get("500897").unwrap().scan_remaining, Some(3));
        // Second call is a no-op once uid already has scan data
        assert_eq!(store.migrate_local_chipo_if_empty(uid).unwrap(), 0);
    }

    #[test]
    fn latest_verified_account_returns_most_recent_non_local() {
        let store = AtlasStore::open_in_memory().unwrap();
        // Only default `local` row exists initially -> None
        assert_eq!(store.latest_verified_account().unwrap(), None);

        // Blank/whitespace account hash should also be ignored
        {
            let conn = store.conn.lock();
            conn.execute(
                "INSERT INTO accounts (account_hash, updated_at) VALUES (?1, ?2)",
                params!["   ", 50_000i64],
            )
            .unwrap();
        }
        assert_eq!(store.latest_verified_account().unwrap(), None);

        // Multiple verified accounts + newer `local`: returns newest non-local verified account
        let acc_old = "AAAA1111OLD";
        let acc_new = "BBBB2222NEW";
        {
            let conn = store.conn.lock();
            conn.execute(
                "INSERT INTO accounts (account_hash, updated_at) VALUES (?1, ?2)",
                params![acc_old, 10_000i64],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO accounts (account_hash, updated_at) VALUES (?1, ?2)",
                params![acc_new, 20_000i64],
            )
            .unwrap();
            conn.execute(
                "UPDATE accounts SET updated_at = ?1 WHERE account_hash = ?2",
                params![99_999i64, LOCAL_ACCOUNT_HASH],
            )
            .unwrap();
        }
        assert_eq!(
            store.latest_verified_account().unwrap().as_deref(),
            Some(acc_new)
        );
    }
}
