use crate::{AtlasStore, now_ms};
use anyhow::Result;
use rusqlite::{Connection, Transaction, params};
use starbond_domain::RouteProgressRecord;

pub(crate) fn init_route_progress_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS route_progress (
            account_hash TEXT NOT NULL,
            route_id TEXT NOT NULL,
            day_key TEXT NOT NULL,
            completed_segment_ids_json TEXT NOT NULL,
            completed_point_ids_json TEXT NOT NULL,
            active_segment_index INTEGER NOT NULL DEFAULT 0,
            updated_at INTEGER NOT NULL,
            PRIMARY KEY (account_hash, route_id, day_key)
        );
        "#,
    )?;
    Ok(())
}

fn decode_string_vec(json: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(json).unwrap_or_default()
}

pub(crate) fn export_all_route_progress_tx(tx: &Transaction<'_>) -> Result<Vec<RouteProgressRecord>> {
    let mut stmt = tx.prepare(
        "SELECT account_hash, route_id, day_key, completed_segment_ids_json,
                completed_point_ids_json, active_segment_index, updated_at
         FROM route_progress
         ORDER BY day_key DESC, updated_at DESC, route_id ASC",
    )?;
    let rows = stmt.query_map([], |row| {
        let seg_json: String = row.get(3)?;
        let pt_json: String = row.get(4)?;
        let active_idx: i64 = row.get(5)?;
        Ok(RouteProgressRecord {
            account_hash: row.get(0)?,
            route_id: row.get(1)?,
            day_key: row.get(2)?,
            completed_segment_ids: decode_string_vec(&seg_json),
            completed_point_ids: decode_string_vec(&pt_json),
            active_segment_index: active_idx.max(0) as usize,
            updated_at: row.get(6)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub(crate) fn restore_all_route_progress_tx(
    tx: &Transaction<'_>,
    records: &[RouteProgressRecord],
) -> Result<()> {
    tx.execute("DELETE FROM route_progress", [])?;
    for rec in records {
        let seg_json = serde_json::to_string(&rec.completed_segment_ids)?;
        let pt_json = serde_json::to_string(&rec.completed_point_ids)?;
        tx.execute(
            "INSERT OR REPLACE INTO route_progress
             (account_hash, route_id, day_key, completed_segment_ids_json,
              completed_point_ids_json, active_segment_index, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                rec.account_hash,
                rec.route_id,
                rec.day_key,
                seg_json,
                pt_json,
                rec.active_segment_index as i64,
                rec.updated_at,
            ],
        )?;
    }
    Ok(())
}

pub(crate) fn clear_all_route_progress_tx(tx: &Transaction<'_>) -> Result<usize> {
    Ok(tx.execute("DELETE FROM route_progress", [])?)
}

impl AtlasStore {
    pub fn list_route_progress(
        &self,
        account_hash: &str,
        day_key: &str,
    ) -> Result<Vec<RouteProgressRecord>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT account_hash, route_id, day_key, completed_segment_ids_json,
                    completed_point_ids_json, active_segment_index, updated_at
             FROM route_progress
             WHERE account_hash = ?1 AND day_key = ?2
             ORDER BY updated_at DESC, route_id ASC",
        )?;
        let rows = stmt.query_map(params![account_hash, day_key], |row| {
            let seg_json: String = row.get(3)?;
            let pt_json: String = row.get(4)?;
            let active_idx: i64 = row.get(5)?;
            Ok(RouteProgressRecord {
                account_hash: row.get(0)?,
                route_id: row.get(1)?,
                day_key: row.get(2)?,
                completed_segment_ids: decode_string_vec(&seg_json),
                completed_point_ids: decode_string_vec(&pt_json),
                active_segment_index: active_idx.max(0) as usize,
                updated_at: row.get(6)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn save_route_progress(
        &self,
        account_hash: &str,
        route_id: &str,
        day_key: &str,
        completed_segment_ids: &[String],
        completed_point_ids: &[String],
        active_segment_index: usize,
    ) -> Result<RouteProgressRecord> {
        let conn = self.conn.lock();
        let updated_at = now_ms();
        let seg_json = serde_json::to_string(completed_segment_ids)?;
        let pt_json = serde_json::to_string(completed_point_ids)?;
        conn.execute(
            "INSERT INTO route_progress
             (account_hash, route_id, day_key, completed_segment_ids_json,
              completed_point_ids_json, active_segment_index, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(account_hash, route_id, day_key) DO UPDATE SET
               completed_segment_ids_json = excluded.completed_segment_ids_json,
               completed_point_ids_json = excluded.completed_point_ids_json,
               active_segment_index = excluded.active_segment_index,
               updated_at = excluded.updated_at",
            params![
                account_hash,
                route_id,
                day_key,
                seg_json,
                pt_json,
                active_segment_index as i64,
                updated_at,
            ],
        )?;
        Ok(RouteProgressRecord {
            account_hash: account_hash.to_string(),
            route_id: route_id.to_string(),
            day_key: day_key.to_string(),
            completed_segment_ids: completed_segment_ids.to_vec(),
            completed_point_ids: completed_point_ids.to_vec(),
            active_segment_index,
            updated_at,
        })
    }

    pub fn reset_route_progress(
        &self,
        account_hash: &str,
        route_id: Option<&str>,
        day_key: &str,
    ) -> Result<()> {
        let conn = self.conn.lock();
        if let Some(rid) = route_id {
            conn.execute(
                "DELETE FROM route_progress
                 WHERE account_hash = ?1 AND route_id = ?2 AND day_key = ?3",
                params![account_hash, rid, day_key],
            )?;
        } else {
            conn.execute(
                "DELETE FROM route_progress
                 WHERE account_hash = ?1 AND day_key = ?2",
                params![account_hash, day_key],
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ProgressBackupFile, ResetProgressScope};
    use starbond_domain::LOCAL_ACCOUNT_HASH;

    #[test]
    fn save_list_day_key_and_account_isolation_and_reset() {
        let store = AtlasStore::open_in_memory().unwrap();
        let acc_a = "ACC_A_ROUTE";
        let acc_b = "ACC_B_ROUTE";

        let saved1 = store
            .save_route_progress(
                acc_a,
                "xysg-egg-thief",
                "2026-04-01",
                &["seg-01".into(), "seg-02".into()],
                &["worldmap_100.json:4800021".into()],
                2,
            )
            .unwrap();
        assert_eq!(saved1.account_hash, acc_a);
        assert_eq!(saved1.route_id, "xysg-egg-thief");
        assert_eq!(saved1.day_key, "2026-04-01");
        assert_eq!(saved1.completed_segment_ids, vec!["seg-01", "seg-02"]);
        assert_eq!(saved1.completed_point_ids, vec!["worldmap_100.json:4800021"]);
        assert_eq!(saved1.active_segment_index, 2);

        // Upsert updates existing row in place
        let updated = store
            .save_route_progress(
                acc_a,
                "xysg-egg-thief",
                "2026-04-01",
                &["seg-01".into(), "seg-02".into(), "seg-03".into()],
                &[
                    "worldmap_100.json:4800021".into(),
                    "worldmap_100.json:4800020".into(),
                ],
                3,
            )
            .unwrap();
        assert_eq!(updated.completed_segment_ids.len(), 3);
        assert_eq!(updated.active_segment_index, 3);

        // Second route on same day, plus another day, plus another account
        store
            .save_route_progress(acc_a, "xysg-quick-sweep", "2026-04-01", &["seg-01".into()], &[], 1)
            .unwrap();
        store
            .save_route_progress(acc_a, "xysg-egg-thief", "2026-04-02", &["seg-01".into()], &[], 1)
            .unwrap();
        store
            .save_route_progress(acc_b, "xysg-egg-thief", "2026-04-01", &["seg-01".into()], &[], 1)
            .unwrap();

        let day1_a = store.list_route_progress(acc_a, "2026-04-01").unwrap();
        assert_eq!(day1_a.len(), 2);
        let egg = day1_a.iter().find(|r| r.route_id == "xysg-egg-thief").unwrap();
        assert_eq!(egg.completed_segment_ids.len(), 3);
        assert_eq!(egg.completed_point_ids.len(), 2);
        assert_eq!(egg.active_segment_index, 3);

        // Day isolation & account isolation
        assert_eq!(store.list_route_progress(acc_a, "2026-04-02").unwrap().len(), 1);
        assert_eq!(store.list_route_progress(acc_b, "2026-04-01").unwrap().len(), 1);
        assert!(store.list_route_progress(LOCAL_ACCOUNT_HASH, "2026-04-01").unwrap().is_empty());

        // Single-route reset only removes target route on that account & day
        store
            .reset_route_progress(acc_a, Some("xysg-egg-thief"), "2026-04-01")
            .unwrap();
        let after_single = store.list_route_progress(acc_a, "2026-04-01").unwrap();
        assert_eq!(after_single.len(), 1);
        assert_eq!(after_single[0].route_id, "xysg-quick-sweep");
        assert_eq!(store.list_route_progress(acc_a, "2026-04-02").unwrap().len(), 1);
        assert_eq!(store.list_route_progress(acc_b, "2026-04-01").unwrap().len(), 1);

        // Full-day reset removes remaining routes for that account & day only
        store.reset_route_progress(acc_a, None, "2026-04-01").unwrap();
        assert!(store.list_route_progress(acc_a, "2026-04-01").unwrap().is_empty());
        assert_eq!(store.list_route_progress(acc_a, "2026-04-02").unwrap().len(), 1);
        assert_eq!(store.list_route_progress(acc_b, "2026-04-01").unwrap().len(), 1);
    }

    #[test]
    fn backup_roundtrip_legacy_compatibility_and_reset_scope_all() {
        let src = AtlasStore::open_in_memory().unwrap();
        src.save_route_progress(
            LOCAL_ACCOUNT_HASH,
            "xysg-egg-thief",
            "2026-04-01",
            &["seg-01".into(), "seg-02".into()],
            &["worldmap_100.json:4800021".into()],
            2,
        )
        .unwrap();

        // 1. Export + import preserves route_progress losslessly
        let backup = src.export_progress_backup(LOCAL_ACCOUNT_HASH).unwrap();
        assert_eq!(backup.route_progress.len(), 1);
        assert_eq!(backup.route_progress[0].route_id, "xysg-egg-thief");
        assert_eq!(backup.route_progress[0].active_segment_index, 2);

        let json = serde_json::to_string_pretty(&backup).unwrap();
        let decoded: ProgressBackupFile = serde_json::from_str(&json).unwrap();
        let dst = AtlasStore::open_in_memory().unwrap();
        dst.import_progress_backup(&decoded).unwrap();
        let restored = dst.list_route_progress(LOCAL_ACCOUNT_HASH, "2026-04-01").unwrap();
        assert_eq!(restored.len(), 1);
        assert_eq!(restored[0].completed_segment_ids, vec!["seg-01", "seg-02"]);
        assert_eq!(restored[0].completed_point_ids, vec!["worldmap_100.json:4800021"]);
        assert_eq!(restored[0].active_segment_index, 2);

        // 2. Legacy 2.0/3.0 backup JSON without `routeProgress` field MUST deserialize and restore cleanly
        let legacy_json = r#"{
            "schemaVersion": "starbond-backup/1",
            "appVersion": "3.0.0",
            "exportedAt": 1700000000000,
            "activeAccountHash": "local",
            "accounts": [],
            "pointProgress": [],
            "chipoProgress": [],
            "scanRuns": [],
            "settings": {}
        }"#;
        let legacy_backup: ProgressBackupFile = serde_json::from_str(legacy_json).unwrap();
        assert!(legacy_backup.route_progress.is_empty());
        dst.import_progress_backup(&legacy_backup).unwrap();
        assert!(
            dst.list_route_progress(LOCAL_ACCOUNT_HASH, "2026-04-01")
                .unwrap()
                .is_empty(),
            "importing legacy backup must clear stale route_progress"
        );

        // 3. ResetProgressScope::PointsOnly and ChipoOnly preserve route_progress; All clears it
        dst.save_route_progress(
            LOCAL_ACCOUNT_HASH,
            "fls-quick-sweep",
            "2026-04-01",
            &["seg-01".into()],
            &[],
            1,
        )
        .unwrap();
        dst.reset_progress(ResetProgressScope::PointsOnly).unwrap();
        assert_eq!(dst.list_route_progress(LOCAL_ACCOUNT_HASH, "2026-04-01").unwrap().len(), 1);

        dst.reset_progress(ResetProgressScope::ChipoOnly).unwrap();
        assert_eq!(dst.list_route_progress(LOCAL_ACCOUNT_HASH, "2026-04-01").unwrap().len(), 1);

        dst.reset_progress(ResetProgressScope::All).unwrap();
        assert!(dst.list_route_progress(LOCAL_ACCOUNT_HASH, "2026-04-01").unwrap().is_empty());
    }
}
