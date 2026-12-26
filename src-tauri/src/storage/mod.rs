//! Local SQLite persistence implementing the exact Room v56 `nova.db` schema,
//! automatic seeding of all 17 devices + 424 EQ presets, and full preset/device/settings CRUD.

use crate::models::device::all_device_variants;
use crate::models::eq::{
    fuzzy_search_presets, seeded_eq_presets, EqPeripheral, EqPresetRecord, IMPORT_EQ_BLACKLIST,
};
use anyhow::{Context, Result};
use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub struct AppDatabase {
    conn: Mutex<Connection>,
    path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct ConnectedDeviceRow {
    pub id: String,
    pub device_id: String,
    pub unique_id: String,
    pub bt_name: String,
    pub last_connected_at: String,
}

impl AppDatabase {
    pub fn default_db_path() -> PathBuf {
        let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
        let dir = base.join("OpenArctisCompanion");
        let _ = std::fs::create_dir_all(&dir);
        let new_db = dir.join("nova.db");
        if !new_db.exists() {
            let legacy_db = base.join("ArctisCompanionWin").join("nova.db");
            if legacy_db.exists() {
                let _ = std::fs::copy(&legacy_db, &new_db);
            }
        }
        new_db
    }

    pub fn open_default() -> Result<Self> {
        Self::open(&Self::default_db_path())
    }

    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let conn = Connection::open(path)
            .with_context(|| format!("failed to open SQLite DB at {}", path.display()))?;
        let db = Self {
            conn: Mutex::new(conn),
            path: path.to_path_buf(),
        };
        db.init_schema_and_seed()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let db = Self {
            conn: Mutex::new(conn),
            path: PathBuf::from(":memory:"),
        };
        db.init_schema_and_seed()?;
        Ok(db)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn init_schema_and_seed(&self) -> Result<()> {
        let mut conn = self.conn.lock();
        conn.execute_batch(
            r#"
            PRAGMA foreign_keys = ON;
            CREATE TABLE IF NOT EXISTS `app_metadata` (
                `key` TEXT NOT NULL,
                `value` TEXT NOT NULL,
                `created_at` TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                `updated_at` TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                PRIMARY KEY(`key`)
            );
            CREATE TABLE IF NOT EXISTS `eq_presets` (
                `id` TEXT NOT NULL,
                `name` TEXT NOT NULL,
                `is_custom` INTEGER NOT NULL DEFAULT 1,
                `is_favorite` INTEGER NOT NULL DEFAULT 0,
                `peripheral_device` INTEGER NOT NULL DEFAULT 0,
                `data` TEXT NOT NULL,
                `created_at` TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                `updated_at` TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                PRIMARY KEY(`id`)
            );
            CREATE UNIQUE INDEX IF NOT EXISTS `index_eq_presets_name_is_custom_peripheral_device`
                ON `eq_presets` (`name`, `is_custom`, `peripheral_device`);
            CREATE TABLE IF NOT EXISTS `devices` (
                `id` TEXT NOT NULL,
                `bt_id` TEXT NOT NULL,
                `engine_product_id` INTEGER NOT NULL,
                `engine_name` TEXT NOT NULL,
                `friendly_name_key` TEXT NOT NULL,
                PRIMARY KEY(`id`)
            );
            CREATE UNIQUE INDEX IF NOT EXISTS `index_devices_bt_id_engine_product_id_engine_name`
                ON `devices` (`bt_id`, `engine_product_id`, `engine_name`);
            CREATE TABLE IF NOT EXISTS `connected_devices` (
                `id` TEXT NOT NULL,
                `device_id` TEXT NOT NULL,
                `unique_id` TEXT NOT NULL,
                `first_connected_at` TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                `last_connected_at` TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                PRIMARY KEY(`id`),
                FOREIGN KEY(`device_id`) REFERENCES `devices`(`id`) ON UPDATE NO ACTION ON DELETE CASCADE
            );
            CREATE UNIQUE INDEX IF NOT EXISTS `index_connected_devices_unique_id`
                ON `connected_devices` (`unique_id`);
            CREATE INDEX IF NOT EXISTS `index_connected_devices_device_id`
                ON `connected_devices` (`device_id`);
            CREATE TABLE IF NOT EXISTS `app_settings` (
                `key` TEXT NOT NULL,
                `value` TEXT NOT NULL,
                `updated_at` TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                PRIMARY KEY(`key`)
            );
            CREATE TABLE IF NOT EXISTS `device_metadata` (
                `id` TEXT NOT NULL,
                `connected_device_id` TEXT NOT NULL,
                `key` TEXT NOT NULL,
                `value` TEXT NOT NULL,
                `type` TEXT NOT NULL,
                `created_at` TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                `updated_at` TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                PRIMARY KEY(`id`),
                FOREIGN KEY(`connected_device_id`) REFERENCES `connected_devices`(`id`) ON UPDATE NO ACTION ON DELETE CASCADE
            );
            CREATE UNIQUE INDEX IF NOT EXISTS `index_device_metadata_connected_device_id_key`
                ON `device_metadata` (`connected_device_id`, `key`);
            CREATE INDEX IF NOT EXISTS `index_device_metadata_connected_device_id`
                ON `device_metadata` (`connected_device_id`);
            "#,
        )?;

        let already_seeded: bool = conn
            .query_row(
                "SELECT value FROM app_metadata WHERE key = 'seeded_v56'",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()?
            .is_some();

        if !already_seeded {
            let tx = conn.transaction()?;

            // 1. Seed 17 devices (matching DatabaseServiceImpl.createDevices)
            {
                let mut stmt = tx.prepare(
                    "INSERT OR IGNORE INTO devices (id, bt_id, engine_product_id, engine_name, friendly_name_key)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                )?;
                for v in all_device_variants() {
                    if let (Some(id), Some(pid), Some(ename), Some(fkey)) = (
                        &v.id,
                        v.engine_product_id,
                        &v.engine_name,
                        &v.friendly_name_key,
                    ) {
                        stmt.execute(params![id, v.bluetooth_name, pid, ename, fkey])?;
                    }
                }
            }

            // 2. Seed all 424 EQ presets (408 speaker + 9 mic + 7 chat)
            {
                let mut stmt = tx.prepare(
                    "INSERT OR IGNORE INTO eq_presets (id, name, is_custom, is_favorite, peripheral_device, data)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                )?;
                for p in seeded_eq_presets() {
                    stmt.execute(params![
                        p.id,
                        p.name,
                        if p.is_custom { 1 } else { 0 },
                        if p.is_favorite { 1 } else { 0 },
                        p.peripheral_device,
                        p.data,
                    ])?;
                }
            }

            // 3. Seed default app_settings
            tx.execute(
                "INSERT OR IGNORE INTO app_settings (key, value) VALUES ('is_user_data_enabled', 'true')",
                [],
            )?;
            tx.execute(
                "INSERT OR IGNORE INTO app_settings (key, value) VALUES ('language', 'auto')",
                [],
            )?;
            tx.execute(
                "INSERT OR IGNORE INTO app_settings (key, value) VALUES ('minimize_to_tray', 'true')",
                [],
            )?;
            tx.execute(
                "INSERT OR REPLACE INTO app_metadata (key, value) VALUES ('seeded_v56', '1')",
                [],
            )?;

            tx.commit()?;
        }

        Ok(())
    }

    pub fn list_presets_for_peripheral(&self, peripheral: EqPeripheral) -> Result<Vec<EqPresetRecord>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT id, name, is_custom, is_favorite, peripheral_device, data
             FROM eq_presets
             WHERE peripheral_device = ?1
             ORDER BY name COLLATE NOCASE ASC",
        )?;
        let rows = stmt
            .query_map([peripheral.db_peripheral_device()], |row| {
                Ok(EqPresetRecord {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    is_custom: row.get::<_, i32>(2)? != 0,
                    is_favorite: row.get::<_, i32>(3)? != 0,
                    peripheral_device: row.get(4)?,
                    data_json: row.get(5)?,
                    ten_band: None,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn search_presets(
        &self,
        peripheral: EqPeripheral,
        query: &str,
    ) -> Result<Vec<EqPresetRecord>> {
        let all = self.list_presets_for_peripheral(peripheral)?;
        Ok(fuzzy_search_presets(&all, query))
    }

    pub fn get_preset_by_name(
        &self,
        name: &str,
        is_custom: bool,
        peripheral: EqPeripheral,
    ) -> Result<Option<EqPresetRecord>> {
        let conn = self.conn.lock();
        let row = conn
            .query_row(
                "SELECT id, name, is_custom, is_favorite, peripheral_device, data
                 FROM eq_presets
                 WHERE name = ?1 COLLATE NOCASE AND is_custom = ?2 AND peripheral_device = ?3",
                params![
                    name,
                    if is_custom { 1 } else { 0 },
                    peripheral.db_peripheral_device()
                ],
                |row| {
                    Ok(EqPresetRecord {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        is_custom: row.get::<_, i32>(2)? != 0,
                        is_favorite: row.get::<_, i32>(3)? != 0,
                        peripheral_device: row.get(4)?,
                        data_json: row.get(5)?,
                        ten_band: None,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    /// Exact `EQPresetsServiceImpl.importEQ` contract:
    /// ignores blacklisted non-custom names, never overwrites existing Sonar preset, otherwise upserts.
    pub fn import_eq_preset(
        &self,
        name: &str,
        is_custom: bool,
        peripheral: EqPeripheral,
        data_json: &str,
    ) -> Result<()> {
        if !is_custom
            && IMPORT_EQ_BLACKLIST
                .iter()
                .any(|b| b.eq_ignore_ascii_case(name))
        {
            return Ok(());
        }
        if let Some(existing) = self.get_preset_by_name(name, is_custom, peripheral)? {
            if !is_custom && existing.is_sonar_preset() {
                return Ok(());
            }
            let conn = self.conn.lock();
            conn.execute(
                "UPDATE eq_presets SET data = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
                params![data_json, existing.id],
            )?;
        } else {
            let id = Uuid::new_v4().to_string();
            let conn = self.conn.lock();
            conn.execute(
                "INSERT INTO eq_presets (id, name, is_custom, is_favorite, peripheral_device, data)
                 VALUES (?1, ?2, ?3, 0, ?4, ?5)",
                params![
                    id,
                    name,
                    if is_custom { 1 } else { 0 },
                    peripheral.db_peripheral_device(),
                    data_json
                ],
            )?;
        }
        Ok(())
    }

    pub fn set_favorite(&self, id: &str, is_favorite: bool) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE eq_presets SET is_favorite = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
            params![if is_favorite { 1 } else { 0 }, id],
        )?;
        Ok(())
    }

    /// Only custom presets may be deleted (matches `EQPresetsServiceImpl.deleteEQPreset`).
    pub fn delete_custom_preset(&self, id: &str) -> Result<bool> {
        let conn = self.conn.lock();
        let affected = conn.execute(
            "DELETE FROM eq_presets WHERE id = ?1 AND is_custom = 1",
            params![id],
        )?;
        Ok(affected > 0)
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        let conn = self.conn.lock();
        let v = conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?;
        Ok(v)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO app_settings (key, value, updated_at) VALUES (?1, ?2, CURRENT_TIMESTAMP)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = CURRENT_TIMESTAMP",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn record_connected_device(&self, device_id: &str, unique_bt_addr: &str) -> Result<String> {
        let conn = self.conn.lock();
        if let Some(existing_id) = conn
            .query_row(
                "SELECT id FROM connected_devices WHERE unique_id = ?1",
                params![unique_bt_addr],
                |row| row.get::<_, String>(0),
            )
            .optional()?
        {
            conn.execute(
                "UPDATE connected_devices SET last_connected_at = CURRENT_TIMESTAMP WHERE id = ?1",
                params![existing_id],
            )?;
            return Ok(existing_id);
        }
        // Ensure device row exists if non-seeded (e.g. Nova Pro Omni)
        let exists: bool = conn
            .query_row(
                "SELECT 1 FROM devices WHERE id = ?1",
                params![device_id],
                |_| Ok(true),
            )
            .optional()?
            .unwrap_or(false);
        if !exists {
            conn.execute(
                "INSERT OR IGNORE INTO devices (id, bt_id, engine_product_id, engine_name, friendly_name_key)
                 VALUES (?1, ?1, 0, ?1, ?1)",
                params![device_id],
            )?;
        }
        let id = Uuid::new_v4().to_string();
        conn.execute(
            "INSERT INTO connected_devices (id, device_id, unique_id) VALUES (?1, ?2, ?3)",
            params![id, device_id, unique_bt_addr],
        )?;
        Ok(id)
    }

    pub fn list_connected_devices(&self) -> Result<Vec<ConnectedDeviceRow>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT cd.id, cd.device_id, cd.unique_id, d.bt_id, cd.last_connected_at
             FROM connected_devices cd
             JOIN devices d ON d.id = cd.device_id
             ORDER BY cd.last_connected_at DESC",
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok(ConnectedDeviceRow {
                    id: row.get(0)?,
                    device_id: row.get(1)?,
                    unique_id: row.get(2)?,
                    bt_name: row.get(3)?,
                    last_connected_at: row.get(4)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn remove_connected_device(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute("DELETE FROM connected_devices WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn set_device_metadata(
        &self,
        connected_device_id: &str,
        key: &str,
        value: &str,
        meta_type: &str,
    ) -> Result<()> {
        let conn = self.conn.lock();
        let id = Uuid::new_v4().to_string();
        conn.execute(
            "INSERT INTO device_metadata (id, connected_device_id, key, value, type)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(connected_device_id, key) DO UPDATE
               SET value = excluded.value, type = excluded.type, updated_at = CURRENT_TIMESTAMP",
            params![id, connected_device_id, key, value, meta_type],
        )?;
        Ok(())
    }

    pub fn get_device_metadata(
        &self,
        connected_device_id: &str,
        key: &str,
    ) -> Result<Option<String>> {
        let conn = self.conn.lock();
        let v = conn
            .query_row(
                "SELECT value FROM device_metadata WHERE connected_device_id = ?1 AND key = ?2",
                params![connected_device_id, key],
                |row| row.get(0),
            )
            .optional()?;
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeds_424_presets_and_17_devices() {
        let db = AppDatabase::open_in_memory().unwrap();
        let spk = db.list_presets_for_peripheral(EqPeripheral::Speaker24Ghz).unwrap();
        let mic = db.list_presets_for_peripheral(EqPeripheral::Mic).unwrap();
        let chat = db.list_presets_for_peripheral(EqPeripheral::SpeakerChat).unwrap();
        assert_eq!(spk.len(), 408);
        assert_eq!(mic.len(), 9);
        assert_eq!(chat.len(), 7);

        // Non-custom preset cannot be deleted
        assert!(!db.delete_custom_preset(&spk[0].id).unwrap());

        // Custom preset can be imported, favorited, and deleted
        db.import_eq_preset("My Test EQ", true, EqPeripheral::SpeakerBt, "{}")
            .unwrap();
        let custom = db
            .get_preset_by_name("My Test EQ", true, EqPeripheral::SpeakerBt)
            .unwrap()
            .expect("custom preset stored");
        db.set_favorite(&custom.id, true).unwrap();
        let reloaded = db
            .get_preset_by_name("My Test EQ", true, EqPeripheral::SpeakerBt)
            .unwrap()
            .unwrap();
        assert!(reloaded.is_favorite);
        assert!(db.delete_custom_preset(&custom.id).unwrap());
    }
}
