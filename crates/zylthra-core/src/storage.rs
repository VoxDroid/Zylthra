use std::path::{Path, PathBuf};

use chrono::Utc;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use crate::error::{Result, ZylthraError};
use crate::schema::DatasetSchema;
use crate::secrets::assert_no_secrets_in_text;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedProjectSummary {
    pub id: String,
    pub name: String,
    pub description: String,
    pub column_count: usize,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunHistoryRecord {
    pub id: String,
    pub project_name: String,
    pub provider_id: String,
    pub row_count: usize,
    pub elapsed_ms: u64,
    pub output_path: String,
    pub format: String,
    pub created_at: String,
}

pub struct ProjectStore {
    db_path: PathBuf,
}

impl ProjectStore {
    pub fn open_default() -> Result<Self> {
        let proj = directories::ProjectDirs::from("com", "VoxDroid", "Zylthra")
            .ok_or_else(|| ZylthraError::Storage("unable to resolve OS config directory".into()))?;
        let dir = proj.config_dir();
        Self::open_at(dir.join("zylthra_v3.sqlite"))
    }

    fn ensure_not_symlink(path: &Path) -> Result<()> {
        if let Ok(meta) = std::fs::symlink_metadata(path) {
            if meta.file_type().is_symlink() {
                return Err(ZylthraError::Storage(format!(
                    "refusing to access symlinked storage path '{}'",
                    path.display()
                )));
            }
        }
        Ok(())
    }

    pub fn open_at(db_path: PathBuf) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                Self::ensure_not_symlink(parent)?;
                std::fs::create_dir_all(parent)?;
                Self::ensure_not_symlink(parent)?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700))?;
                }
            }
        }
        Self::ensure_not_symlink(&db_path)?;
        let store = Self { db_path };
        let conn = store.connect()?;
        conn.execute_batch(
            "PRAGMA secure_delete = ON;
             PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS projects (
                 id TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 description TEXT NOT NULL,
                 column_count INTEGER NOT NULL,
                 schema_json TEXT NOT NULL,
                 updated_at TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS run_history (
                 id TEXT PRIMARY KEY,
                 project_name TEXT NOT NULL,
                 provider_id TEXT NOT NULL,
                 row_count INTEGER NOT NULL,
                 elapsed_ms INTEGER NOT NULL,
                 output_path TEXT NOT NULL,
                 format TEXT NOT NULL,
                 created_at TEXT NOT NULL
             );",
        )
        .map_err(|e| ZylthraError::Storage(e.to_string()))?;

        store.harden_permissions()?;
        Ok(store)
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    fn harden_permissions(&self) -> Result<()> {
        Self::ensure_not_symlink(&self.db_path)?;
        for suffix in ["-wal", "-shm"] {
            let mut s = self.db_path.as_os_str().to_os_string();
            s.push(suffix);
            let sidecar = PathBuf::from(s);
            Self::ensure_not_symlink(&sidecar)?;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::Permissions::from_mode(0o600);
            if self.db_path.exists() {
                std::fs::set_permissions(&self.db_path, mode.clone())?;
            }
            for suffix in ["-wal", "-shm"] {
                let mut s = self.db_path.as_os_str().to_os_string();
                s.push(suffix);
                let sidecar = PathBuf::from(s);
                if sidecar.exists() {
                    std::fs::set_permissions(&sidecar, mode.clone())?;
                }
            }
        }
        Ok(())
    }

    fn connect(&self) -> Result<Connection> {
        Self::ensure_not_symlink(&self.db_path)?;
        for suffix in ["-wal", "-shm"] {
            let mut s = self.db_path.as_os_str().to_os_string();
            s.push(suffix);
            Self::ensure_not_symlink(&PathBuf::from(s))?;
        }
        let conn =
            Connection::open(&self.db_path).map_err(|e| ZylthraError::Storage(e.to_string()))?;
        conn.busy_timeout(std::time::Duration::from_secs(5))
            .map_err(|e| ZylthraError::Storage(e.to_string()))?;
        conn.pragma_update(None, "secure_delete", "ON")
            .map_err(|e| ZylthraError::Storage(e.to_string()))?;
        Ok(conn)
    }

    pub fn save_project(&self, id: &str, schema: &DatasetSchema) -> Result<SavedProjectSummary> {
        schema.validate()?;
        assert_no_secrets_in_text(id)?;
        let schema_json = serde_json::to_string(schema)?;
        assert_no_secrets_in_text(&schema_json)?;

        let col_count = schema.primary_table()?.columns.len();
        let now = Utc::now().to_rfc3339();
        let conn = self.connect()?;
        conn.execute(
            "INSERT INTO projects (id, name, description, column_count, schema_json, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                 name = excluded.name,
                 description = excluded.description,
                 column_count = excluded.column_count,
                 schema_json = excluded.schema_json,
                 updated_at = excluded.updated_at",
            params![
                id,
                schema.metadata.name,
                schema.metadata.description,
                col_count as i64,
                schema_json,
                now
            ],
        )
        .map_err(|e| ZylthraError::Storage(e.to_string()))?;
        self.harden_permissions()?;

        Ok(SavedProjectSummary {
            id: id.to_string(),
            name: schema.metadata.name.clone(),
            description: schema.metadata.description.clone(),
            column_count: col_count,
            updated_at: now,
        })
    }

    pub fn list_projects(&self) -> Result<Vec<SavedProjectSummary>> {
        let conn = self.connect()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, name, description, column_count, updated_at
                 FROM projects ORDER BY updated_at DESC",
            )
            .map_err(|e| ZylthraError::Storage(e.to_string()))?;
        let rows = stmt
            .query_map([], |r| {
                Ok(SavedProjectSummary {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    description: r.get(2)?,
                    column_count: r.get::<_, i64>(3)? as usize,
                    updated_at: r.get(4)?,
                })
            })
            .map_err(|e| ZylthraError::Storage(e.to_string()))?;

        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(|e| ZylthraError::Storage(e.to_string()))?);
        }
        Ok(out)
    }

    pub fn load_project(&self, id: &str) -> Result<DatasetSchema> {
        let conn = self.connect()?;
        let json: String = conn
            .query_row(
                "SELECT schema_json FROM projects WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .map_err(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => {
                    ZylthraError::Storage(format!("project '{id}' not found"))
                }
                other => ZylthraError::Storage(format!("failed to load project '{id}': {other}")),
            })?;
        DatasetSchema::from_json(&json)
    }

    pub fn delete_project(&self, id: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute("DELETE FROM projects WHERE id = ?1", params![id])
            .map_err(|e| ZylthraError::Storage(e.to_string()))?;
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .map_err(|e| ZylthraError::Storage(e.to_string()))?;
        self.harden_permissions()?;
        Ok(())
    }

    pub fn record_run(&self, record: &RunHistoryRecord) -> Result<()> {
        assert_no_secrets_in_text(&record.id)?;
        assert_no_secrets_in_text(&record.project_name)?;
        assert_no_secrets_in_text(&record.provider_id)?;
        assert_no_secrets_in_text(&record.output_path)?;
        assert_no_secrets_in_text(&record.format)?;
        let conn = self.connect()?;
        conn.execute(
            "INSERT INTO run_history (id, project_name, provider_id, row_count, elapsed_ms, output_path, format, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                record.id,
                record.project_name,
                record.provider_id,
                record.row_count as i64,
                record.elapsed_ms as i64,
                record.output_path,
                record.format,
                record.created_at
            ],
        )
        .map_err(|e| ZylthraError::Storage(e.to_string()))?;
        self.harden_permissions()?;
        Ok(())
    }

    pub fn list_runs(&self, limit: usize) -> Result<Vec<RunHistoryRecord>> {
        let conn = self.connect()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, project_name, provider_id, row_count, elapsed_ms, output_path, format, created_at
                 FROM run_history ORDER BY created_at DESC LIMIT ?1",
            )
            .map_err(|e| ZylthraError::Storage(e.to_string()))?;
        let rows = stmt
            .query_map(params![i64::try_from(limit).unwrap_or(i64::MAX)], |r| {
                Ok(RunHistoryRecord {
                    id: r.get(0)?,
                    project_name: r.get(1)?,
                    provider_id: r.get(2)?,
                    row_count: r.get::<_, i64>(3)? as usize,
                    elapsed_ms: r.get::<_, i64>(4)? as u64,
                    output_path: r.get(5)?,
                    format: r.get(6)?,
                    created_at: r.get(7)?,
                })
            })
            .map_err(|e| ZylthraError::Storage(e.to_string()))?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(|e| ZylthraError::Storage(e.to_string()))?);
        }
        Ok(out)
    }
}
