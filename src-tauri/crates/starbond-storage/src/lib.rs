mod route_progress;

use anyhow::{Context, Result};
use parking_lot::Mutex;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use starbond_domain::{
    AccountProfile, LOCAL_ACCOUNT_HASH, PointCompletionKind, PointProgressRecord, REWARD_GOAL,
    RouteProgressRecord, ScanRunSummary, StarbondStatus, StoredChipoProgress,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

pub(crate) fn now_ms() -> i64 {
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

pub const BACKUP_SCHEMA_VERSION: &str = "starbond-backup/1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupAccountRow {
    pub account_hash: String,
    pub alias: Option<String>,
    pub star_level: Option<i32>,
    pub home_level: Option<i32>,
    pub main_story_title: Option<String>,
    pub main_story_objective: Option<String>,
    pub main_story_image_b64: Option<String>,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupPointRow {
    pub account_hash: String,
    pub map_id: String,
    pub point_key: String,
    pub status: PointCompletionKind,
    pub ignore_auto_complete: bool,
    pub is_aerial: bool,
    pub custom_label: Option<String>,
    pub custom_x: Option<f64>,
    pub custom_y: Option<f64>,
    pub custom_angle: Option<f64>,
    pub custom_scale: Option<f64>,
    pub custom_template_b64: Option<String>,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupChipoRow {
    pub account_hash: String,
    pub species_id: String,
    pub scan_status: Option<StarbondStatus>,
    pub scan_remaining: Option<i32>,
    pub scan_updated_at: Option<i64>,
    pub live_remaining: Option<i32>,
    pub live_updated_at: Option<i64>,
    pub manual_caught: Option<i32>,
    pub is_favorite: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupScanRunRow {
    pub run_id: String,
    pub account_hash: Option<String>,
    pub is_supplement: bool,
    pub is_complete: bool,
    pub confirmed_count: i32,
    pub total_count: i32,
    pub elapsed_ms: i64,
    pub records_json: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressBackupFile {
    pub schema_version: String,
    pub app_version: String,
    pub exported_at: i64,
    pub active_account_hash: String,
    pub accounts: Vec<BackupAccountRow>,
    pub point_progress: Vec<BackupPointRow>,
    pub chipo_progress: Vec<BackupChipoRow>,
    pub scan_runs: Vec<BackupScanRunRow>,
    pub settings: HashMap<String, String>,
    #[serde(default)]
    pub route_progress: Vec<RouteProgressRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupExportSummary {
    pub file_path: String,
    pub accounts_count: usize,
    pub points_count: usize,
    pub chipos_count: usize,
    pub scan_runs_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupRestoreSummary {
    pub accounts_count: usize,
    pub points_count: usize,
    pub chipos_count: usize,
    pub scan_runs_count: usize,
    pub restored_account_hash: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResetProgressScope {
    PointsOnly,
    ChipoOnly,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResetProgressSummary {
    pub scope: ResetProgressScope,
    pub cleared_points: usize,
    pub cleared_chipos: usize,
    pub cleared_scan_runs: usize,
}

fn ensure_parent_dir(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    Ok(())
}

fn append_path_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

fn is_corruption_error(err: &rusqlite::Error) -> bool {
    if let rusqlite::Error::SqliteFailure(sqlite_err, msg) = err {
        if matches!(
            sqlite_err.code,
            rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase
        ) {
            return true;
        }
        if let Some(m) = msg {
            let lower = m.to_ascii_lowercase();
            if lower.contains("malformed")
                || lower.contains("not a database")
                || lower.contains("corrupt")
            {
                return true;
            }
        }
    }
    let lower = err.to_string().to_ascii_lowercase();
    lower.contains("malformed")
        || lower.contains("not a database")
        || lower.contains("corrupt")
}

fn is_corruption_anyhow(err: &anyhow::Error) -> bool {
    if err.chain().any(|cause| {
        cause
            .downcast_ref::<rusqlite::Error>()
            .is_some_and(is_corruption_error)
    }) {
        return true;
    }
    let lower = format!("{err:#}").to_ascii_lowercase();
    lower.contains("malformed")
        || lower.contains("not a database")
        || lower.contains("corrupt")
}

fn quick_check_ok(conn: &Connection) -> std::result::Result<bool, rusqlite::Error> {
    let mut stmt = conn.prepare("PRAGMA quick_check(1)")?;
    let mut rows = stmt.query([])?;
    if let Some(row) = rows.next()? {
        let status: String = row.get(0)?;
        return Ok(status.eq_ignore_ascii_case("ok"));
    }
    Ok(true)
}

fn quarantine_corrupt_db(path: &Path, reason: &str) -> Result<PathBuf> {
    let stamp = now_ms().max(0);
    let mut corrupt_base = append_path_suffix(path, &format!(".corrupt.{stamp}"));
    if corrupt_base.exists() {
        corrupt_base = append_path_suffix(
            path,
            &format!(".corrupt.{stamp}-{}", Uuid::new_v4().simple()),
        );
    }
    let wal_path = append_path_suffix(path, "-wal");
    let shm_path = append_path_suffix(path, "-shm");
    let corrupt_wal = append_path_suffix(&corrupt_base, "-wal");
    let corrupt_shm = append_path_suffix(&corrupt_base, "-shm");

    if path.exists() {
        std::fs::rename(path, &corrupt_base).with_context(|| {
            format!(
                "无法隔离损坏的数据库 {} -> {}",
                path.display(),
                corrupt_base.display()
            )
        })?;
    }
    for (src, dst) in [(&wal_path, &corrupt_wal), (&shm_path, &corrupt_shm)] {
        if src.exists() {
            if let Err(err) = std::fs::rename(src, dst) {
                if err.kind() != std::io::ErrorKind::NotFound {
                    let _ = std::fs::remove_file(src);
                }
            }
        }
    }
    eprintln!(
        "[starbond-storage] 检测到损坏的数据库 {} ({reason})，已隔离备份至 {} 并重建新库",
        path.display(),
        corrupt_base.display()
    );
    Ok(corrupt_base)
}

enum OpenOutcome {
    Ok(AtlasStore),
    Corrupt(String),
    Fatal(anyhow::Error),
}

pub struct AtlasStore {
    pub(crate) conn: Mutex<Connection>,
    point_progress_epoch: AtomicU64,
}

impl AtlasStore {
    pub fn point_progress_epoch(&self) -> u64 {
        self.point_progress_epoch.load(Ordering::Acquire)
    }

    #[inline]
    fn bump_point_progress_epoch(&self) {
        self.point_progress_epoch.fetch_add(1, Ordering::AcqRel);
    }
    fn try_open_store(path: &Path) -> OpenOutcome {
        let conn = match Connection::open(path) {
            Ok(c) => c,
            Err(e) if is_corruption_error(&e) => return OpenOutcome::Corrupt(e.to_string()),
            Err(e) => {
                return OpenOutcome::Fatal(
                    anyhow::Error::new(e).context(format!("无法打开数据库: {:?}", path)),
                );
            }
        };
        if let Err(e) = conn.busy_timeout(std::time::Duration::from_secs(5)) {
            drop(conn);
            return if is_corruption_error(&e) {
                OpenOutcome::Corrupt(e.to_string())
            } else {
                OpenOutcome::Fatal(anyhow::Error::new(e).context("设置数据库 busy_timeout 失败"))
            };
        }
        match quick_check_ok(&conn) {
            Ok(true) => {}
            Ok(false) => {
                drop(conn);
                return OpenOutcome::Corrupt("PRAGMA quick_check(1) 返回非 ok".into());
            }
            Err(e) if is_corruption_error(&e) => {
                drop(conn);
                return OpenOutcome::Corrupt(e.to_string());
            }
            Err(e) => {
                drop(conn);
                return OpenOutcome::Fatal(anyhow::Error::new(e).context("数据库完整性检查失败"));
            }
        }
        let store = Self {
            conn: Mutex::new(conn),
            point_progress_epoch: AtomicU64::new(1),
        };
        match store.init_schema() {
            Ok(()) => OpenOutcome::Ok(store),
            Err(e) if is_corruption_anyhow(&e) => {
                let reason = format!("{e:#}");
                drop(store);
                OpenOutcome::Corrupt(reason)
            }
            Err(e) => {
                drop(store);
                OpenOutcome::Fatal(e)
            }
        }
    }

    pub fn open(path: &Path) -> Result<Self> {
        ensure_parent_dir(path)?;
        match Self::try_open_store(path) {
            OpenOutcome::Ok(store) => Ok(store),
            OpenOutcome::Fatal(err) => Err(err),
            OpenOutcome::Corrupt(reason) => {
                quarantine_corrupt_db(path, &reason)?;
                match Self::try_open_store(path) {
                    OpenOutcome::Ok(store) => Ok(store),
                    OpenOutcome::Corrupt(reason2) => Err(anyhow::anyhow!(
                        "重建数据库后仍检测到损坏 ({:?}): {reason2}",
                        path
                    )),
                    OpenOutcome::Fatal(err) => Err(err),
                }
            }
        }
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let store = Self {
            conn: Mutex::new(conn),
            point_progress_epoch: AtomicU64::new(1),
        };
        store.init_schema()?;
        Ok(store)
    }

    fn init_schema(&self) -> Result<()> {
        let conn = self.conn.lock();
        if let Err(wal_err) = conn.execute_batch("PRAGMA journal_mode = WAL;") {
            if is_corruption_error(&wal_err) {
                return Err(wal_err.into());
            }
            eprintln!(
                "[starbond-storage] 启用 WAL 日志模式失败 ({wal_err})，回退至 DELETE 模式"
            );
            if let Err(del_err) = conn.execute_batch("PRAGMA journal_mode = DELETE;") {
                if is_corruption_error(&del_err) {
                    return Err(del_err.into());
                }
                eprintln!(
                    "[starbond-storage] 回退 DELETE 日志模式返回非致命错误 ({del_err})，继续初始化"
                );
            }
        }
        conn.execute_batch(
            r#"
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
        route_progress::init_route_progress_schema(&conn)?;
        // Ensure default local account row exists without triggering a startup write
        // transaction when the database is already initialized.
        let has_local_account: bool = conn
            .query_row(
                "SELECT 1 FROM accounts WHERE account_hash = ?1",
                params![LOCAL_ACCOUNT_HASH],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
        if !has_local_account {
            conn.execute(
                "INSERT OR IGNORE INTO accounts (account_hash, alias, updated_at) VALUES (?1, '本地探索档', ?2)",
                params![LOCAL_ACCOUNT_HASH, now_ms()],
            )?;
        }
        Ok(())
    }

    pub fn ensure_account(&self, account_hash: &str) -> Result<AccountProfile> {
        let conn = self.conn.lock();
        if let Some(existing) = Self::read_account_inner(&conn, account_hash)? {
            return Ok(existing);
        }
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

    fn latest_verified_account_on(conn: &Connection) -> Result<Option<String>> {
        // Prefer verified accounts that actually have scanned Chipo progress or profile info
        // over empty phantom shells created by transient HUD OCR misreads.
        conn.query_row(
            "SELECT a.account_hash
             FROM accounts a
             LEFT JOIN (
                 SELECT account_hash,
                        SUM(CASE WHEN scan_status IS NOT NULL THEN 1 ELSE 0 END) AS scan_cnt,
                        COUNT(*) AS row_cnt
                 FROM chipo_progress
                 GROUP BY account_hash
             ) c ON c.account_hash = a.account_hash
             WHERE a.account_hash != ?1 AND TRIM(a.account_hash) != ''
             ORDER BY (COALESCE(c.scan_cnt, 0) > 0) DESC,
                      COALESCE(c.scan_cnt, 0) DESC,
                      (a.star_level IS NOT NULL OR a.home_level IS NOT NULL) DESC,
                      (COALESCE(c.row_cnt, 0) > 0) DESC,
                      a.updated_at DESC
             LIMIT 1",
            params![LOCAL_ACCOUNT_HASH],
            |row| row.get(0),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn latest_verified_account(&self) -> Result<Option<String>> {
        let conn = self.conn.lock();
        Self::latest_verified_account_on(&conn)
    }

    /// Returns true if `account_hash` already has authoritative saved progress
    /// (at least one catalog scan entry or read profile level), distinguishing a
    /// real previously-used account from an empty or phantom OCR shell.
    pub fn account_has_saved_data(&self, account_hash: &str) -> Result<bool> {
        let conn = self.conn.lock();
        let has_profile: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM accounts
                 WHERE account_hash = ?1 AND (star_level IS NOT NULL OR home_level IS NOT NULL)",
                params![account_hash],
                |row| row.get(0),
            )
            .unwrap_or(0);
        if has_profile > 0 {
            return Ok(true);
        }
        let scan_rows: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM chipo_progress
                 WHERE account_hash = ?1 AND scan_status IS NOT NULL",
                params![account_hash],
                |row| row.get(0),
            )
            .unwrap_or(0);
        Ok(scan_rows > 0)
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

        let undo_entry = if new_status == PointCompletionKind::Uncompleted || !record_undo {
            tx.execute(
                "DELETE FROM undo_log WHERE account_hash = ?1 AND map_id = ?2 AND point_key = ?3",
                params![account_hash, map_id, point_key],
            )?;
            None
        } else if previous_status != new_status {
            tx.execute(
                "DELETE FROM undo_log WHERE account_hash = ?1 AND map_id = ?2 AND point_key = ?3",
                params![account_hash, map_id, point_key],
            )?;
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
        self.bump_point_progress_epoch();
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
        if entry.is_some() {
            self.bump_point_progress_epoch();
        }
        Ok(entry)
    }

    pub fn restore_automatic_point(
        &self,
        account_hash: &str,
        map_id: &str,
        point_key: &str,
    ) -> Result<bool> {
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        let changed = tx.execute(
            "UPDATE point_progress
             SET status = 'uncompleted', ignore_auto_complete = 1, updated_at = ?1
             WHERE account_hash = ?2 AND map_id = ?3 AND point_key = ?4 AND status = 'automatic'",
            params![now_ms(), account_hash, map_id, point_key],
        )?;
        tx.execute(
            "DELETE FROM undo_log
             WHERE account_hash = ?1 AND map_id = ?2 AND point_key = ?3 AND is_automatic = 1",
            params![account_hash, map_id, point_key],
        )?;
        tx.commit()?;
        if changed > 0 {
            self.bump_point_progress_epoch();
        }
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
        self.bump_point_progress_epoch();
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
        self.bump_point_progress_epoch();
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
                     DO UPDATE SET status = 'wiki_import',
                                   updated_at = excluded.updated_at
                     WHERE point_progress.status = 'uncompleted'",
                    params![account_hash, map_id, key, now],
                )?;
                if changed > 0 {
                    inserted += 1;
                }
            }
        }
        tx.commit()?;
        if inserted > 0 {
            self.bump_point_progress_epoch();
        }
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
    /// migrate `local`'s Chipo progress into the verified account and clear `local` so
    /// Account A's progress can never leak into a different Account B later.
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
               live_remaining = COALESCE(chipo_progress.live_remaining, excluded.live_remaining),
               live_updated_at = COALESCE(chipo_progress.live_updated_at, excluded.live_updated_at),
               manual_caught = COALESCE(chipo_progress.manual_caught, excluded.manual_caught),
               is_favorite = MAX(chipo_progress.is_favorite, excluded.is_favorite)",
            params![target_account, LOCAL_ACCOUNT_HASH],
        )?;
        if copied > 0 {
            tx.execute(
                "DELETE FROM chipo_progress WHERE account_hash = ?1",
                params![LOCAL_ACCOUNT_HASH],
            )?;
        }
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
        if caught.is_some() {
            // Clear stale live_remaining/live_updated_at so the manual fix takes immediate effect
            // even if a mistaken live reward had recorded 0, while future real captures can still
            // record LiveReward above ManualOverride.
            conn.execute(
                "INSERT INTO chipo_progress (account_hash, species_id, manual_caught, live_remaining, live_updated_at)
                 VALUES (?1, ?2, ?3, NULL, NULL)
                 ON CONFLICT(account_hash, species_id)
                 DO UPDATE SET manual_caught = excluded.manual_caught,
                               live_remaining = NULL,
                               live_updated_at = NULL",
                params![account_hash, species_id, caught],
            )?;
        } else {
            conn.execute(
                "INSERT INTO chipo_progress (account_hash, species_id, manual_caught)
                 VALUES (?1, ?2, NULL)
                 ON CONFLICT(account_hash, species_id)
                 DO UPDATE SET manual_caught = NULL",
                params![account_hash, species_id],
            )?;
        }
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
        self.save_scan_run_with_applied_ids(
            account_hash,
            apply_to_account,
            is_supplement,
            is_complete,
            total_count,
            elapsed_ms,
            records,
            None,
        )
    }

    pub fn save_scan_run_with_applied_ids(
        &self,
        account_hash: Option<&str>,
        apply_to_account: bool,
        is_supplement: bool,
        is_complete: bool,
        total_count: i32,
        elapsed_ms: i64,
        records: &[ScannedEntryRecord],
        applied_species_ids: Option<&std::collections::HashSet<String>>,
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
                if applied_species_ids.is_some_and(|ids| !ids.contains(&r.species_id)) {
                    continue;
                }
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

    pub fn export_progress_backup(&self, active_account_hash: &str) -> Result<ProgressBackupFile> {
        use base64::Engine as _;
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;

        let accounts: Vec<BackupAccountRow> = {
            let mut stmt = tx.prepare(
                "SELECT account_hash, alias, star_level, home_level, main_story_title,
                        main_story_objective, main_story_image, updated_at
                 FROM accounts ORDER BY updated_at DESC",
            )?;
            let rows = stmt.query_map([], |row| {
                let img: Option<Vec<u8>> = row.get(6)?;
                Ok(BackupAccountRow {
                    account_hash: row.get(0)?,
                    alias: row.get(1)?,
                    star_level: row.get(2)?,
                    home_level: row.get(3)?,
                    main_story_title: row.get(4)?,
                    main_story_objective: row.get(5)?,
                    main_story_image_b64: img
                        .map(|b| base64::engine::general_purpose::STANDARD.encode(b)),
                    updated_at: row.get(7)?,
                })
            })?;
            rows.collect::<std::result::Result<Vec<_>, _>>()?
        };

        let point_progress: Vec<BackupPointRow> = {
            let mut stmt = tx.prepare(
                "SELECT account_hash, map_id, point_key, status, ignore_auto_complete, is_aerial,
                        custom_label, custom_x, custom_y, custom_angle, custom_scale, custom_template, updated_at
                 FROM point_progress",
            )?;
            let rows = stmt.query_map([], |row| {
                let tpl: Option<Vec<u8>> = row.get(11)?;
                Ok(BackupPointRow {
                    account_hash: row.get(0)?,
                    map_id: row.get(1)?,
                    point_key: row.get(2)?,
                    status: Self::str_to_status(&row.get::<_, String>(3)?),
                    ignore_auto_complete: row.get::<_, i32>(4)? != 0,
                    is_aerial: row.get::<_, i32>(5)? != 0,
                    custom_label: row.get(6)?,
                    custom_x: row.get(7)?,
                    custom_y: row.get(8)?,
                    custom_angle: row.get(9)?,
                    custom_scale: row.get(10)?,
                    custom_template_b64: tpl
                        .map(|b| base64::engine::general_purpose::STANDARD.encode(b)),
                    updated_at: row.get(12)?,
                })
            })?;
            rows.collect::<std::result::Result<Vec<_>, _>>()?
        };

        let chipo_progress: Vec<BackupChipoRow> = {
            let mut stmt = tx.prepare(
                "SELECT account_hash, species_id, scan_status, scan_remaining, scan_updated_at,
                        live_remaining, live_updated_at, manual_caught, is_favorite
                 FROM chipo_progress",
            )?;
            let rows = stmt.query_map([], |row| {
                let scan_str: Option<String> = row.get(2)?;
                Ok(BackupChipoRow {
                    account_hash: row.get(0)?,
                    species_id: row.get(1)?,
                    scan_status: scan_str.as_deref().map(Self::str_to_chipo_status),
                    scan_remaining: row.get(3)?,
                    scan_updated_at: row.get(4)?,
                    live_remaining: row.get(5)?,
                    live_updated_at: row.get(6)?,
                    manual_caught: row.get(7)?,
                    is_favorite: row.get::<_, i32>(8)? != 0,
                })
            })?;
            rows.collect::<std::result::Result<Vec<_>, _>>()?
        };

        let scan_runs: Vec<BackupScanRunRow> = {
            let mut stmt = tx.prepare(
                "SELECT run_id, account_hash, is_supplement, is_complete, confirmed_count,
                        total_count, elapsed_ms, records_json, created_at
                 FROM scan_runs ORDER BY created_at DESC",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok(BackupScanRunRow {
                    run_id: row.get(0)?,
                    account_hash: row.get(1)?,
                    is_supplement: row.get::<_, i32>(2)? != 0,
                    is_complete: row.get::<_, i32>(3)? != 0,
                    confirmed_count: row.get(4)?,
                    total_count: row.get(5)?,
                    elapsed_ms: row.get(6)?,
                    records_json: row.get(7)?,
                    created_at: row.get(8)?,
                })
            })?;
            rows.collect::<std::result::Result<Vec<_>, _>>()?
        };

        let settings: HashMap<String, String> = {
            let mut stmt = tx.prepare("SELECT key, value_json FROM settings")?;
            let rows = stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?;
            let mut map = HashMap::new();
            for r in rows {
                let (k, v) = r?;
                map.insert(k, v);
            }
            map
        };

        let route_progress = route_progress::export_all_route_progress_tx(&tx)?;

        tx.commit()?;
        Ok(ProgressBackupFile {
            schema_version: BACKUP_SCHEMA_VERSION.to_string(),
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            exported_at: now_ms(),
            active_account_hash: active_account_hash.to_string(),
            accounts,
            point_progress,
            chipo_progress,
            scan_runs,
            settings,
            route_progress,
        })
    }

    pub fn import_progress_backup(
        &self,
        backup: &ProgressBackupFile,
    ) -> Result<BackupRestoreSummary> {
        use base64::Engine as _;
        if backup.schema_version != BACKUP_SCHEMA_VERSION {
            anyhow::bail!("不支持的备份文件格式或版本: {}", backup.schema_version);
        }

        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;

        tx.execute("DELETE FROM undo_log", [])?;
        tx.execute("DELETE FROM point_progress", [])?;
        tx.execute("DELETE FROM chipo_progress", [])?;
        tx.execute("DELETE FROM scan_runs", [])?;
        tx.execute("DELETE FROM accounts", [])?;
        tx.execute("DELETE FROM settings", [])?;

        for acc in &backup.accounts {
            let img = match &acc.main_story_image_b64 {
                Some(b64) => Some(
                    base64::engine::general_purpose::STANDARD
                        .decode(b64)
                        .with_context(|| format!("账号 {} 剧情截图数据损坏", acc.account_hash))?,
                ),
                None => None,
            };
            tx.execute(
                "INSERT OR REPLACE INTO accounts
                 (account_hash, alias, star_level, home_level, main_story_title,
                  main_story_objective, main_story_image, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    acc.account_hash,
                    acc.alias,
                    acc.star_level,
                    acc.home_level,
                    acc.main_story_title,
                    acc.main_story_objective,
                    img,
                    acc.updated_at
                ],
            )?;
        }

        // Always guarantee default `local` account row exists
        tx.execute(
            "INSERT OR IGNORE INTO accounts (account_hash, alias, updated_at) VALUES (?1, '本地探索档', ?2)",
            params![LOCAL_ACCOUNT_HASH, now_ms()],
        )?;

        for pt in &backup.point_progress {
            let tpl = match &pt.custom_template_b64 {
                Some(b64) => Some(
                    base64::engine::general_purpose::STANDARD
                        .decode(b64)
                        .with_context(|| format!("点位 {} 模板数据损坏", pt.point_key))?,
                ),
                None => None,
            };
            tx.execute(
                "INSERT OR REPLACE INTO point_progress
                 (account_hash, map_id, point_key, status, ignore_auto_complete, is_aerial,
                  custom_label, custom_x, custom_y, custom_angle, custom_scale, custom_template, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    pt.account_hash,
                    pt.map_id,
                    pt.point_key,
                    Self::status_to_str(pt.status),
                    if pt.ignore_auto_complete { 1 } else { 0 },
                    if pt.is_aerial { 1 } else { 0 },
                    pt.custom_label,
                    pt.custom_x,
                    pt.custom_y,
                    pt.custom_angle,
                    pt.custom_scale,
                    tpl,
                    pt.updated_at
                ],
            )?;
        }

        for cp in &backup.chipo_progress {
            tx.execute(
                "INSERT OR REPLACE INTO chipo_progress
                 (account_hash, species_id, scan_status, scan_remaining, scan_updated_at,
                  live_remaining, live_updated_at, manual_caught, is_favorite)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    cp.account_hash,
                    cp.species_id,
                    cp.scan_status.map(Self::chipo_status_to_str),
                    cp.scan_remaining,
                    cp.scan_updated_at,
                    cp.live_remaining,
                    cp.live_updated_at,
                    cp.manual_caught,
                    if cp.is_favorite { 1 } else { 0 }
                ],
            )?;
        }

        for run in &backup.scan_runs {
            tx.execute(
                "INSERT OR REPLACE INTO scan_runs
                 (run_id, account_hash, is_supplement, is_complete, confirmed_count,
                  total_count, elapsed_ms, records_json, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    run.run_id,
                    run.account_hash,
                    if run.is_supplement { 1 } else { 0 },
                    if run.is_complete { 1 } else { 0 },
                    run.confirmed_count,
                    run.total_count,
                    run.elapsed_ms,
                    run.records_json,
                    run.created_at
                ],
            )?;
        }

        for (k, v) in &backup.settings {
            tx.execute(
                "INSERT INTO settings (key, value_json) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
                params![k, v],
            )?;
        }

        route_progress::restore_all_route_progress_tx(&tx, &backup.route_progress)?;

        let active_candidate = backup.active_account_hash.trim();
        let active_verified_exists = !active_candidate.is_empty()
            && active_candidate != LOCAL_ACCOUNT_HASH
            && tx
                .query_row(
                    "SELECT 1 FROM accounts WHERE account_hash = ?1",
                    params![active_candidate],
                    |_| Ok(()),
                )
                .optional()?
                .is_some();

        // Keep restored_account_hash consistent with `resolve_initial_account`:
        // - Honor an explicit verified account present in `accounts`.
        // - Otherwise (missing, empty, or `"local"`), pick the best verified account using
        //   the exact same priority order as `latest_verified_account` (skipping phantom shells),
        //   falling back to `local` only when no verified account exists.
        let restored_account_hash = if active_verified_exists {
            active_candidate.to_string()
        } else {
            Self::latest_verified_account_on(&tx)?
                .unwrap_or_else(|| LOCAL_ACCOUNT_HASH.to_string())
        };

        if restored_account_hash != LOCAL_ACCOUNT_HASH {
            let json = serde_json::to_string(&restored_account_hash)?;
            tx.execute(
                "INSERT INTO settings (key, value_json) VALUES ('last_verified_account', ?1)
                 ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
                params![json],
            )?;
        } else {
            tx.execute("DELETE FROM settings WHERE key = 'last_verified_account'", [])?;
        }

        let accounts_count: usize =
            tx.query_row("SELECT COUNT(*) FROM accounts", [], |row| row.get::<_, i64>(0))? as usize;
        let points_count = backup.point_progress.len();
        let chipos_count = backup.chipo_progress.len();
        let scan_runs_count = backup.scan_runs.len();

        tx.commit()?;
        self.bump_point_progress_epoch();
        Ok(BackupRestoreSummary {
            accounts_count,
            points_count,
            chipos_count,
            scan_runs_count,
            restored_account_hash,
        })
    }

    pub fn reset_progress(&self, scope: ResetProgressScope) -> Result<ResetProgressSummary> {
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;

        let (cleared_points, cleared_chipos, cleared_scan_runs) = match scope {
            ResetProgressScope::PointsOnly => {
                let pts = tx.execute("DELETE FROM point_progress", [])?;
                tx.execute("DELETE FROM undo_log", [])?;
                (pts, 0, 0)
            }
            ResetProgressScope::ChipoOnly => {
                let chipos = tx.execute("DELETE FROM chipo_progress", [])?;
                let runs = tx.execute("DELETE FROM scan_runs", [])?;
                (0, chipos, runs)
            }
            ResetProgressScope::All => {
                let pts = tx.execute("DELETE FROM point_progress", [])?;
                tx.execute("DELETE FROM undo_log", [])?;
                let chipos = tx.execute("DELETE FROM chipo_progress", [])?;
                let runs = tx.execute("DELETE FROM scan_runs", [])?;
                route_progress::clear_all_route_progress_tx(&tx)?;
                tx.execute(
                    "UPDATE accounts
                     SET star_level = NULL,
                         home_level = NULL,
                         main_story_title = NULL,
                         main_story_objective = NULL,
                         main_story_image = NULL",
                    [],
                )?;
                (pts, chipos, runs)
            }
        };

        tx.commit()?;
        if matches!(scope, ResetProgressScope::PointsOnly | ResetProgressScope::All) {
            self.bump_point_progress_epoch();
        }
        Ok(ResetProgressSummary {
            scope,
            cleared_points,
            cleared_chipos,
            cleared_scan_runs,
        })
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

    #[test]
    fn export_and_import_progress_backup_roundtrip_is_lossless() {
        let src = AtlasStore::open_in_memory().unwrap();
        let uid = "ABCD1234VERIFIED";
        src.update_account_info(
            uid,
            Some(42),
            Some(12),
            Some("星原旅途"),
            Some("前往晨曦林地"),
            Some(&[1u8, 2, 3, 4, 255]),
        )
        .unwrap();
        src.set_point_status(
            LOCAL_ACCOUNT_HASH,
            "tc-100000",
            "p-1",
            PointCompletionKind::Manual,
            "宝箱A",
            true,
        )
        .unwrap();
        src.toggle_aerial(LOCAL_ACCOUNT_HASH, "tc-100000", "p-1")
            .unwrap();
        src.register_custom_point(
            LOCAL_ACCOUNT_HASH,
            "tc-100000",
            "local-custom-1",
            "自定义奇遇",
            100.5,
            200.25,
            0.5,
            2.0,
            &[9u8, 8, 7, 6],
        )
        .unwrap();
        src.save_scan_run(
            Some(uid),
            true,
            false,
            true,
            215,
            15000,
            &[ScannedEntryRecord {
                species_id: "500023".into(),
                status: StarbondStatus::Remaining,
                remaining: Some(2),
            }],
        )
        .unwrap();
        src.record_live_chipo_reward(uid, "500023", 1).unwrap();
        src.toggle_favorite_chipo(uid, "500023").unwrap();
        src.set_setting("theme", "\"dark\"").unwrap();

        let backup = src.export_progress_backup(uid).unwrap();
        assert_eq!(backup.schema_version, BACKUP_SCHEMA_VERSION);
        assert_eq!(backup.active_account_hash, uid);
        assert_eq!(backup.point_progress.len(), 2);
        assert_eq!(backup.chipo_progress.len(), 1);
        assert_eq!(backup.scan_runs.len(), 1);

        let json = serde_json::to_string_pretty(&backup).unwrap();
        let decoded: ProgressBackupFile = serde_json::from_str(&json).unwrap();

        let dst = AtlasStore::open_in_memory().unwrap();
        let summary = dst.import_progress_backup(&decoded).unwrap();
        assert_eq!(summary.restored_account_hash, uid);
        assert_eq!(summary.points_count, 2);
        assert_eq!(summary.chipos_count, 1);
        assert_eq!(summary.scan_runs_count, 1);

        let restored_acc = dst.get_account(uid).unwrap();
        assert_eq!(restored_acc.star_level, Some(42));
        assert_eq!(restored_acc.home_level, Some(12));
        assert_eq!(restored_acc.main_story_title.as_deref(), Some("星原旅途"));
        assert!(restored_acc.has_story_image);
        assert_eq!(
            dst.get_story_image(uid).unwrap().as_deref(),
            Some(&[1u8, 2, 3, 4, 255][..])
        );

        let pts = dst
            .list_point_progress(LOCAL_ACCOUNT_HASH, "tc-100000")
            .unwrap();
        assert_eq!(pts.len(), 2);
        let p1 = pts.iter().find(|p| p.point_key == "p-1").unwrap();
        assert_eq!(p1.status, PointCompletionKind::Manual);
        assert!(p1.is_aerial);
        let custom = pts.iter().find(|p| p.point_key == "local-custom-1").unwrap();
        assert_eq!(custom.custom_label.as_deref(), Some("自定义奇遇"));
        assert!(custom.custom_template_b64.is_some());

        let chipos = dst.list_chipo_progress(uid).unwrap();
        let c = chipos.get("500023").unwrap();
        assert_eq!(c.scan_remaining, Some(2));
        assert_eq!(c.live_remaining, Some(1));
        assert!(c.is_favorite);

        assert_eq!(dst.list_scan_runs(10).unwrap().len(), 1);
        assert_eq!(dst.get_setting("theme").unwrap().as_deref(), Some("\"dark\""));
    }

    #[test]
    fn reset_progress_respects_points_chipo_and_all_scopes() {
        let store = AtlasStore::open_in_memory().unwrap();
        let uid = "UID_RESET_TEST";
        let seed = |s: &AtlasStore| {
            s.update_account_info(
                uid,
                Some(30),
                Some(8),
                Some("主线"),
                Some("目标"),
                Some(&[7u8, 7]),
            )
            .unwrap();
            s.set_point_status(
                LOCAL_ACCOUNT_HASH,
                "tc-100000",
                "pt-a",
                PointCompletionKind::Manual,
                "点A",
                true,
            )
            .unwrap();
            s.save_scan_run(
                Some(uid),
                true,
                false,
                true,
                215,
                5000,
                &[ScannedEntryRecord {
                    species_id: "500023".into(),
                    status: StarbondStatus::Remaining,
                    remaining: Some(3),
                }],
            )
            .unwrap();
        };

        // 1. PointsOnly keeps chipo & scan_runs intact
        seed(&store);
        let r_pts = store.reset_progress(ResetProgressScope::PointsOnly).unwrap();
        assert_eq!(r_pts.cleared_points, 1);
        assert_eq!(r_pts.cleared_chipos, 0);
        assert_eq!(r_pts.cleared_scan_runs, 0);
        assert!(store.list_point_progress(LOCAL_ACCOUNT_HASH, "tc-100000").unwrap().is_empty());
        assert_eq!(store.list_chipo_progress(uid).unwrap().len(), 1);
        assert_eq!(store.list_scan_runs(10).unwrap().len(), 1);

        // 2. ChipoOnly keeps points intact
        seed(&store);
        let r_ch = store.reset_progress(ResetProgressScope::ChipoOnly).unwrap();
        assert_eq!(r_ch.cleared_points, 0);
        assert_eq!(r_ch.cleared_chipos, 1);
        assert_eq!(r_ch.cleared_scan_runs, 2);
        assert_eq!(store.list_point_progress(LOCAL_ACCOUNT_HASH, "tc-100000").unwrap().len(), 1);
        assert!(store.list_chipo_progress(uid).unwrap().is_empty());
        assert!(store.list_scan_runs(10).unwrap().is_empty());

        // 3. All clears points, chipo, scan_runs, and account metadata while keeping account_hash rows
        seed(&store);
        let r_all = store.reset_progress(ResetProgressScope::All).unwrap();
        assert_eq!(r_all.cleared_points, 1);
        assert_eq!(r_all.cleared_chipos, 1);
        assert_eq!(r_all.cleared_scan_runs, 1);
        assert!(store.list_point_progress(LOCAL_ACCOUNT_HASH, "tc-100000").unwrap().is_empty());
        assert!(store.list_chipo_progress(uid).unwrap().is_empty());
        assert!(store.list_scan_runs(10).unwrap().is_empty());
        assert_eq!(store.latest_verified_account().unwrap().as_deref(), Some(uid));
        let acc = store.get_account(uid).unwrap();
        assert_eq!(acc.star_level, None);
        assert_eq!(acc.home_level, None);
        assert_eq!(acc.main_story_title, None);
        assert!(!acc.has_story_image);
    }

    #[test]
    fn import_progress_backup_rejects_invalid_schema_without_modifying_store() {
        let store = AtlasStore::open_in_memory().unwrap();
        store
            .set_point_status(
                LOCAL_ACCOUNT_HASH,
                "tc-100000",
                "keep-me",
                PointCompletionKind::Manual,
                "保留点位",
                false,
            )
            .unwrap();

        let bad_backup = ProgressBackupFile {
            schema_version: "starbond-backup/999".into(),
            app_version: "9.9.9".into(),
            exported_at: 0,
            active_account_hash: LOCAL_ACCOUNT_HASH.into(),
            accounts: vec![],
            point_progress: vec![],
            chipo_progress: vec![],
            scan_runs: vec![],
            settings: HashMap::new(),
            route_progress: vec![],
        };

        let err = store.import_progress_backup(&bad_backup).unwrap_err();
        assert!(err.to_string().contains("不支持的备份文件格式或版本"));
        // Existing database rows MUST remain completely untouched
        let pts = store
            .list_point_progress(LOCAL_ACCOUNT_HASH, "tc-100000")
            .unwrap();
        assert_eq!(pts.len(), 1);
        assert_eq!(pts[0].point_key, "keep-me");
    }

    #[test]
    fn latest_verified_account_prefers_scanned_account_over_newer_empty_phantom_shell() {
        let store = AtlasStore::open_in_memory().unwrap();
        let real = "575AF866358EE6B5EC39D54B39FCF33888A5F377AA8EDD0D16358854C98E7AFA";
        let phantom_empty = "AF6D4602D416E7CAB1AC394AB5400A696171DF5541BEF44C8CB98980BF8A0820";
        let phantom_live = "5C34B7A60381A58C23B46C7555EC70C41D232D93904E2F2A9008494D511977AE";

        store.ensure_account(real).unwrap();
        store
            .save_scan_run(
                Some(real),
                true,
                false,
                true,
                215,
                1000,
                &[ScannedEntryRecord {
                    species_id: "500005".into(),
                    status: StarbondStatus::Remaining,
                    remaining: Some(3),
                }],
            )
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        store.ensure_account(phantom_live).unwrap();
        store.record_live_chipo_reward(phantom_live, "500006", 0).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        store.ensure_account(phantom_empty).unwrap();

        assert_eq!(store.latest_verified_account().unwrap().as_deref(), Some(real));
        assert!(store.account_has_saved_data(real).unwrap());
        assert!(!store.account_has_saved_data(phantom_live).unwrap());
        assert!(!store.account_has_saved_data(phantom_empty).unwrap());
    }

    #[test]
    fn manual_override_clears_stale_live_reward_and_allows_future_live_capture() {
        use starbond_domain::{ChipoSpecies, ProgressSource, resolve_effective_progress};

        let store = AtlasStore::open_in_memory().unwrap();
        let sp = ChipoSpecies {
            id: "500023".into(),
            name: "苗鸡".into(),
            number: "12".into(),
            reward_goal: 5,
            regions: vec![],
            spawn_regions: vec![],
            habitats: vec![],
            portrait: None,
        };

        // Mistaken live reward records remaining = 0 (Completed)
        assert!(store.record_live_chipo_reward(LOCAL_ACCOUNT_HASH, "500023", 0).unwrap());
        let before = store.list_chipo_progress(LOCAL_ACCOUNT_HASH).unwrap();
        let eff_before = resolve_effective_progress(&sp, before.get("500023"), true);
        assert_eq!(eff_before.source, ProgressSource::LiveReward);
        assert_eq!(eff_before.status, StarbondStatus::Completed);
        assert_eq!(eff_before.remaining, Some(0));

        // User manually fixes caught = 2 (remaining = 3) -> clears stale live_remaining & live_updated_at
        store
            .set_manual_chipo_caught(LOCAL_ACCOUNT_HASH, "500023", Some(2))
            .unwrap();
        let after_manual = store.list_chipo_progress(LOCAL_ACCOUNT_HASH).unwrap();
        let row_manual = after_manual.get("500023").unwrap();
        assert_eq!(row_manual.manual_caught, Some(2));
        assert_eq!(row_manual.live_remaining, None);
        assert_eq!(row_manual.live_updated_at, None);
        let eff_manual = resolve_effective_progress(&sp, Some(row_manual), true);
        assert_eq!(eff_manual.source, ProgressSource::ManualOverride);
        assert_eq!(eff_manual.status, StarbondStatus::Remaining);
        assert_eq!(eff_manual.caught, Some(2));
        assert_eq!(eff_manual.remaining, Some(3));

        // Subsequent real live capture (caught 3/5 -> remaining = 2) advances naturally above ManualOverride
        assert!(store.record_live_chipo_reward(LOCAL_ACCOUNT_HASH, "500023", 2).unwrap());
        let after_live = store.list_chipo_progress(LOCAL_ACCOUNT_HASH).unwrap();
        let eff_live = resolve_effective_progress(&sp, after_live.get("500023"), true);
        assert_eq!(eff_live.source, ProgressSource::LiveReward);
        assert_eq!(eff_live.status, StarbondStatus::Remaining);
        assert_eq!(eff_live.caught, Some(3));
        assert_eq!(eff_live.remaining, Some(2));
    }

    #[test]
    fn supplement_scan_preserves_untouched_species_live_and_manual_progress() {
        use std::collections::HashSet;

        let store = AtlasStore::open_in_memory().unwrap();
        let uid = "UID_SUPP_TEST";

        // Initial full scan for species A (500001) and B (500002)
        store
            .save_scan_run(
                Some(uid),
                true,
                false,
                true,
                2,
                5000,
                &[
                    ScannedEntryRecord {
                        species_id: "500001".into(),
                        status: StarbondStatus::Remaining,
                        remaining: Some(4),
                    },
                    ScannedEntryRecord {
                        species_id: "500002".into(),
                        status: StarbondStatus::Remaining,
                        remaining: Some(3),
                    },
                ],
            )
            .unwrap();

        // User gets live reward on A, manually edits B, and species C (500003) was missing
        store.record_live_chipo_reward(uid, "500001", 1).unwrap();
        store.set_manual_chipo_caught(uid, "500002", Some(4)).unwrap();

        // Supplement scan only newly scanned C (500003), while merged records contain A, B, C
        let applied: HashSet<String> = ["500003".to_string()].into_iter().collect();
        let merged = vec![
            ScannedEntryRecord {
                species_id: "500001".into(),
                status: StarbondStatus::Remaining,
                remaining: Some(4),
            },
            ScannedEntryRecord {
                species_id: "500002".into(),
                status: StarbondStatus::Remaining,
                remaining: Some(3),
            },
            ScannedEntryRecord {
                species_id: "500003".into(),
                status: StarbondStatus::Completed,
                remaining: Some(0),
            },
        ];
        let summary = store
            .save_scan_run_with_applied_ids(
                Some(uid),
                true,
                true,
                true,
                3,
                1500,
                &merged,
                Some(&applied),
            )
            .unwrap();

        // Full merged snapshot is still stored in scan_runs.records_json
        let archived = store.get_scan_run_records(&summary.run_id).unwrap();
        assert_eq!(archived.len(), 3);

        // Untouched A & B preserve live_remaining & manual_caught; newly scanned C is updated
        let progress = store.list_chipo_progress(uid).unwrap();
        let a = progress.get("500001").unwrap();
        assert_eq!(a.live_remaining, Some(1));
        assert!(a.live_updated_at.is_some());

        let b = progress.get("500002").unwrap();
        assert_eq!(b.manual_caught, Some(4));

        let c = progress.get("500003").unwrap();
        assert_eq!(c.scan_status, Some(StarbondStatus::Completed));
        assert_eq!(c.scan_remaining, Some(0));
    }

    #[test]
    fn migrate_local_chipo_clears_local_and_preserves_conflict_fields() {
        let store = AtlasStore::open_in_memory().unwrap();
        let acc_a = "AAAA0001ACCOUNT_A";
        let acc_b = "BBBB0002ACCOUNT_B";

        // Seed `local` with scanned + live + manual + favorite progress
        store
            .save_scan_run(
                Some(LOCAL_ACCOUNT_HASH),
                true,
                false,
                true,
                2,
                3000,
                &[
                    ScannedEntryRecord {
                        species_id: "500010".into(),
                        status: StarbondStatus::Remaining,
                        remaining: Some(4),
                    },
                    ScannedEntryRecord {
                        species_id: "500011".into(),
                        status: StarbondStatus::Remaining,
                        remaining: Some(3),
                    },
                ],
            )
            .unwrap();
        store
            .record_live_chipo_reward(LOCAL_ACCOUNT_HASH, "500010", 2)
            .unwrap();
        store
            .set_manual_chipo_caught(LOCAL_ACCOUNT_HASH, "500011", Some(3))
            .unwrap();
        store
            .toggle_favorite_chipo(LOCAL_ACCOUNT_HASH, "500010")
            .unwrap();

        // Target Account A already has a row for 500010 (only favorited=0, manual_caught=4)
        // and a row for 500011 (only favorited=1, manual_caught=None, live=None) — no scan_status yet
        store.ensure_account(acc_a).unwrap();
        store.set_manual_chipo_caught(acc_a, "500010", Some(4)).unwrap();
        store.toggle_favorite_chipo(acc_a, "500011").unwrap();

        let copied = store.migrate_local_chipo_if_empty(acc_a).unwrap();
        assert_eq!(copied, 2);

        // Conflict resolution preserves existing target fields AND backfills NULL fields from local
        let map_a = store.list_chipo_progress(acc_a).unwrap();
        let r10 = map_a.get("500010").unwrap();
        assert_eq!(r10.scan_remaining, Some(4));
        assert_eq!(r10.live_remaining, Some(2));
        assert!(r10.live_updated_at.is_some());
        assert_eq!(r10.manual_caught, Some(4)); // target's existing manual_caught preserved
        assert!(r10.is_favorite); // MAX(0, 1) = 1

        let r11 = map_a.get("500011").unwrap();
        assert_eq!(r11.scan_remaining, Some(3));
        assert_eq!(r11.manual_caught, Some(3)); // backfilled from local instead of lost
        assert!(r11.is_favorite); // MAX(1, 0) = 1

        // `local` rows MUST be cleared so Account B cannot inherit Account A's old local rows
        assert!(store.list_chipo_progress(LOCAL_ACCOUNT_HASH).unwrap().is_empty());
        assert_eq!(store.migrate_local_chipo_if_empty(acc_b).unwrap(), 0);
        assert!(store.list_chipo_progress(acc_b).unwrap().is_empty());
    }

    #[test]
    fn restore_and_overwrite_clear_stale_undo_logs() {
        let store = AtlasStore::open_in_memory().unwrap();
        let map_id = "tc-100000";
        let pt = "worldmap_100.json:400248";

        // 1. Auto complete -> restore -> manual complete -> undo(Some(true)) leaves manual intact
        assert!(
            store
                .set_point_status(
                    LOCAL_ACCOUNT_HASH,
                    map_id,
                    pt,
                    PointCompletionKind::Automatic,
                    "花苞",
                    true,
                )
                .unwrap()
                .is_some()
        );
        assert!(
            store
                .restore_automatic_point(LOCAL_ACCOUNT_HASH, map_id, pt)
                .unwrap()
        );
        assert!(
            store
                .set_point_status(
                    LOCAL_ACCOUNT_HASH,
                    map_id,
                    pt,
                    PointCompletionKind::Manual,
                    "花苞",
                    true,
                )
                .unwrap()
                .is_some()
        );
        assert!(
            store
                .undo_last_point(LOCAL_ACCOUNT_HASH, Some(true))
                .unwrap()
                .is_none()
        );
        let pts = store.list_point_progress(LOCAL_ACCOUNT_HASH, map_id).unwrap();
        assert_eq!(pts[0].status, PointCompletionKind::Manual);

        // 2. Manual uncheck deletes stale undo_log so undo_last_point(None) does not resurrect
        store
            .set_point_status(
                LOCAL_ACCOUNT_HASH,
                map_id,
                pt,
                PointCompletionKind::Uncompleted,
                "花苞",
                false,
            )
            .unwrap();
        assert!(
            store
                .undo_last_point(LOCAL_ACCOUNT_HASH, None)
                .unwrap()
                .is_none()
        );

        // 3. Direct overwrite: auto complete -> manual complete (no restore) clears older auto undo
        store
            .set_point_status(
                LOCAL_ACCOUNT_HASH,
                map_id,
                pt,
                PointCompletionKind::Automatic,
                "花苞",
                true,
            )
            .unwrap();
        store
            .set_point_status(
                LOCAL_ACCOUNT_HASH,
                map_id,
                pt,
                PointCompletionKind::Manual,
                "花苞",
                true,
            )
            .unwrap();
        assert!(
            store
                .undo_last_point(LOCAL_ACCOUNT_HASH, Some(true))
                .unwrap()
                .is_none()
        );
        let pts2 = store.list_point_progress(LOCAL_ACCOUNT_HASH, map_id).unwrap();
        assert_eq!(pts2[0].status, PointCompletionKind::Manual);
    }

    #[test]
    fn open_sets_sqlite_busy_timeout() {
        let dir = std::env::temp_dir().join(format!("starbond-busy-test-{}", Uuid::new_v4()));
        let db_path = dir.join("atlas.db");
        let store = AtlasStore::open(&db_path).unwrap();
        let timeout_ms: i64 = {
            let conn = store.conn.lock();
            conn.query_row("PRAGMA busy_timeout", [], |row| row.get(0))
                .unwrap()
        };
        assert_eq!(timeout_ms, 5000);
        drop(store);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_progress_backup_clears_stale_settings_and_skips_phantom_fallback() {
        let src = AtlasStore::open_in_memory().unwrap();
        let real = "REAL_SCANNED_ACCOUNT_001";
        let phantom = "PHANTOM_EMPTY_ACCOUNT_002";

        src.ensure_account(real).unwrap();
        src.save_scan_run(
            Some(real),
            true,
            false,
            true,
            1,
            1000,
            &[ScannedEntryRecord {
                species_id: "500005".into(),
                status: StarbondStatus::Remaining,
                remaining: Some(3),
            }],
        )
        .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        src.ensure_account(phantom).unwrap();
        src.set_setting("theme", "\"light\"").unwrap();

        // Export with empty active_account_hash -> fallback must pick `real`, not newer empty `phantom`
        let mut backup = src.export_progress_backup("").unwrap();

        let dst = AtlasStore::open_in_memory().unwrap();
        dst.set_setting("stale_setting", "\"should_be_deleted\"").unwrap();
        dst.set_setting("guide_hotkey", "\"F9\"").unwrap();

        let summary = dst.import_progress_backup(&backup).unwrap();
        assert_eq!(summary.restored_account_hash, real);
        assert_eq!(dst.get_setting("stale_setting").unwrap(), None);
        assert_eq!(dst.get_setting("guide_hotkey").unwrap(), None);
        assert_eq!(dst.get_setting("theme").unwrap().as_deref(), Some("\"light\""));
        assert_eq!(
            dst.get_setting("last_verified_account").unwrap().as_deref(),
            Some(format!("\"{real}\"").as_str())
        );

        // When backup.active_account_hash is "local" but verified accounts exist,
        // restored_account_hash stays aligned with resolve_initial_account (`real`).
        backup.active_account_hash = LOCAL_ACCOUNT_HASH.into();
        let summary_local_with_verified = dst.import_progress_backup(&backup).unwrap();
        assert_eq!(summary_local_with_verified.restored_account_hash, real);

        // When no verified accounts exist, restored_account_hash is "local" and last_verified_account is cleared
        let local_only = AtlasStore::open_in_memory().unwrap();
        let local_backup = local_only.export_progress_backup(LOCAL_ACCOUNT_HASH).unwrap();
        let summary_local = dst.import_progress_backup(&local_backup).unwrap();
        assert_eq!(summary_local.restored_account_hash, LOCAL_ACCOUNT_HASH);
        assert_eq!(dst.get_setting("last_verified_account").unwrap(), None);
    }

    #[test]
    fn import_wiki_completed_only_updates_uncompleted_and_preserves_updated_at() {
        let store = AtlasStore::open_in_memory().unwrap();
        let map_id = "tc-100000";

        // Existing manual completion and existing uncompleted point
        store
            .set_point_status(
                LOCAL_ACCOUNT_HASH,
                map_id,
                "pt-manual",
                PointCompletionKind::Manual,
                "手动",
                false,
            )
            .unwrap();
        store
            .set_point_status(
                LOCAL_ACCOUNT_HASH,
                map_id,
                "pt-uncompleted",
                PointCompletionKind::Uncompleted,
                "未完",
                false,
            )
            .unwrap();

        let mut maps = HashMap::new();
        maps.insert(
            map_id.to_string(),
            vec![
                "pt-manual".into(),
                "pt-uncompleted".into(),
                "pt-new".into(),
            ],
        );

        let first_changed = store.import_wiki_completed(LOCAL_ACCOUNT_HASH, &maps).unwrap();
        // pt-uncompleted (updated) + pt-new (inserted) = 2; pt-manual skipped
        assert_eq!(first_changed, 2);

        let before_pts = store.list_point_progress(LOCAL_ACCOUNT_HASH, map_id).unwrap();
        let ts_new = before_pts.iter().find(|p| p.point_key == "pt-new").unwrap().updated_at;
        let ts_manual = before_pts.iter().find(|p| p.point_key == "pt-manual").unwrap().updated_at;

        std::thread::sleep(std::time::Duration::from_millis(10));

        // Re-importing the exact same set must report 0 changed and preserve existing updated_at
        let second_changed = store.import_wiki_completed(LOCAL_ACCOUNT_HASH, &maps).unwrap();
        assert_eq!(second_changed, 0);

        let after_pts = store.list_point_progress(LOCAL_ACCOUNT_HASH, map_id).unwrap();
        let p_new = after_pts.iter().find(|p| p.point_key == "pt-new").unwrap();
        let p_manual = after_pts.iter().find(|p| p.point_key == "pt-manual").unwrap();
        let p_uncomp = after_pts.iter().find(|p| p.point_key == "pt-uncompleted").unwrap();
        assert_eq!(p_new.status, PointCompletionKind::WikiImport);
        assert_eq!(p_new.updated_at, ts_new);
        assert_eq!(p_manual.status, PointCompletionKind::Manual);
        assert_eq!(p_manual.updated_at, ts_manual);
        assert_eq!(p_uncomp.status, PointCompletionKind::WikiImport);
    }

    #[test]
    fn corrupt_database_file_is_quarantined_and_recovered_cleanly() {
        let dir = std::env::temp_dir().join(format!("starbond-corrupt-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("atlas.db");

        let garbage = b"not a sqlite db at all";
        std::fs::write(&db_path, garbage).unwrap();

        let store = AtlasStore::open(&db_path).unwrap();
        let acc = store.get_account(LOCAL_ACCOUNT_HASH).unwrap();
        assert_eq!(acc.account_hash, LOCAL_ACCOUNT_HASH);
        store.set_setting("recovered", "\"yes\"").unwrap();
        assert_eq!(
            store.get_setting("recovered").unwrap().as_deref(),
            Some("\"yes\"")
        );
        drop(store);

        let entries: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        let corrupt_db = entries
            .iter()
            .find(|name| {
                name.starts_with("atlas.db.corrupt.")
                    && !name.ends_with("-wal")
                    && !name.ends_with("-shm")
            })
            .expect("quarantined corrupt db backup must exist");
        assert_eq!(std::fs::read(dir.join(corrupt_db)).unwrap(), garbage);

        // Also verify quarantine_corrupt_db directly preserves db + -wal + -shm sidecars when present.
        let sidecar_dir =
            std::env::temp_dir().join(format!("starbond-quarantine-sidecar-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&sidecar_dir).unwrap();
        let sc_db = sidecar_dir.join("atlas.db");
        let sc_wal = sidecar_dir.join("atlas.db-wal");
        let sc_shm = sidecar_dir.join("atlas.db-shm");
        std::fs::write(&sc_db, b"bad db").unwrap();
        std::fs::write(&sc_wal, b"bad wal").unwrap();
        std::fs::write(&sc_shm, b"bad shm").unwrap();

        let quarantined = quarantine_corrupt_db(&sc_db, "test corruption").unwrap();
        assert!(!sc_db.exists());
        assert!(!sc_wal.exists());
        assert!(!sc_shm.exists());
        assert_eq!(std::fs::read(&quarantined).unwrap(), b"bad db");
        assert_eq!(
            std::fs::read(append_path_suffix(&quarantined, "-wal")).unwrap(),
            b"bad wal"
        );
        assert_eq!(
            std::fs::read(append_path_suffix(&quarantined, "-shm")).unwrap(),
            b"bad shm"
        );

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&sidecar_dir);
    }

    #[test]
    fn open_handles_bare_relative_filename_parent_safely() {
        // Path::new("atlas.db").parent() returns Some("") which fails create_dir_all if unguarded.
        assert!(ensure_parent_dir(Path::new("atlas.db")).is_ok());

        let dir = std::env::temp_dir().join(format!("starbond-parent-test-{}", Uuid::new_v4()));
        let nested = dir.join("sub").join("atlas.db");
        assert!(!dir.exists());
        assert!(ensure_parent_dir(&nested).is_ok());
        assert!(dir.join("sub").is_dir());

        // Also verify reopening an initialized DB preserves existing data cleanly.
        let store = AtlasStore::open(&nested).unwrap();
        let initial_ts = store.get_account(LOCAL_ACCOUNT_HASH).unwrap().updated_at;
        drop(store);
        std::thread::sleep(std::time::Duration::from_millis(5));
        let reopened = AtlasStore::open(&nested).unwrap();
        assert_eq!(
            reopened.get_account(LOCAL_ACCOUNT_HASH).unwrap().updated_at,
            initial_ts
        );
        drop(reopened);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn point_progress_epoch_increments_on_every_point_mutation() {
        let store = AtlasStore::open_in_memory().unwrap();
        let map_id = "tc-100000";
        let pt = "worldmap_100.json:400248";

        let mut prev = store.point_progress_epoch();
        assert_eq!(prev, 1);

        // Read-only query must not change epoch
        let _ = store.list_point_progress(LOCAL_ACCOUNT_HASH, map_id).unwrap();
        assert_eq!(store.point_progress_epoch(), prev);

        // 1. set_point_status
        store
            .set_point_status(
                LOCAL_ACCOUNT_HASH,
                map_id,
                pt,
                PointCompletionKind::Automatic,
                "花苞",
                true,
            )
            .unwrap();
        let next = store.point_progress_epoch();
        assert!(next > prev, "set_point_status must bump epoch");
        prev = next;

        // 2. toggle_aerial
        store.toggle_aerial(LOCAL_ACCOUNT_HASH, map_id, pt).unwrap();
        let next = store.point_progress_epoch();
        assert!(next > prev, "toggle_aerial must bump epoch");
        prev = next;

        // 3. register_custom_point
        store
            .register_custom_point(
                LOCAL_ACCOUNT_HASH,
                map_id,
                "custom-1",
                "自定义",
                10.0,
                20.0,
                0.0,
                1.0,
                &[1, 2, 3],
            )
            .unwrap();
        let next = store.point_progress_epoch();
        assert!(next > prev, "register_custom_point must bump epoch");
        prev = next;

        // 4. undo_last_point (when an undo entry exists)
        assert!(store.undo_last_point(LOCAL_ACCOUNT_HASH, Some(true)).unwrap().is_some());
        let next = store.point_progress_epoch();
        assert!(next > prev, "undo_last_point must bump epoch");
        prev = next;

        // No-op undo must not bump epoch
        assert!(store.undo_last_point(LOCAL_ACCOUNT_HASH, Some(true)).unwrap().is_none());
        assert_eq!(store.point_progress_epoch(), prev);

        // 5. restore_automatic_point
        store
            .set_point_status(
                LOCAL_ACCOUNT_HASH,
                map_id,
                pt,
                PointCompletionKind::Automatic,
                "花苞",
                true,
            )
            .unwrap();
        prev = store.point_progress_epoch();
        assert!(store.restore_automatic_point(LOCAL_ACCOUNT_HASH, map_id, pt).unwrap());
        let next = store.point_progress_epoch();
        assert!(next > prev, "restore_automatic_point must bump epoch");
        prev = next;

        // 6. import_wiki_completed
        let mut wiki_maps = HashMap::new();
        wiki_maps.insert(map_id.to_string(), vec!["wiki-pt-1".to_string()]);
        assert_eq!(store.import_wiki_completed(LOCAL_ACCOUNT_HASH, &wiki_maps).unwrap(), 1);
        let next = store.point_progress_epoch();
        assert!(next > prev, "import_wiki_completed must bump epoch");
        prev = next;

        // 7. reset_progress(ChipoOnly) must NOT bump point_progress_epoch
        store.reset_progress(ResetProgressScope::ChipoOnly).unwrap();
        assert_eq!(store.point_progress_epoch(), prev);

        // 8. reset_progress(PointsOnly) MUST bump epoch
        store.reset_progress(ResetProgressScope::PointsOnly).unwrap();
        let next = store.point_progress_epoch();
        assert!(next > prev, "reset_progress(PointsOnly) must bump epoch");
        prev = next;

        // 9. import_progress_backup MUST bump epoch
        let backup = store.export_progress_backup(LOCAL_ACCOUNT_HASH).unwrap();
        assert_eq!(store.point_progress_epoch(), prev);
        store.import_progress_backup(&backup).unwrap();
        let next = store.point_progress_epoch();
        assert!(next > prev, "import_progress_backup must bump epoch");
        prev = next;

        // 10. reset_progress(All) MUST bump epoch
        store.reset_progress(ResetProgressScope::All).unwrap();
        let next = store.point_progress_epoch();
        assert!(next > prev, "reset_progress(All) must bump epoch");
    }
}
