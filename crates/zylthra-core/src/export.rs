use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Result, ZylthraError};
use crate::schema::{CellValue, DataRow};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Csv,
    Jsonl,
    Json,
    Sql,
    Sqlite,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportOptions {
    pub format: ExportFormat,
    pub table_name: String,
    #[serde(default = "default_true")]
    pub neutralize_csv_formulas: bool,
}

fn default_true() -> bool {
    true
}

const WINDOWS_RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Sanitize a user-provided filename to prevent path traversal and OS-reserved names.
pub fn sanitize_filename(raw: &str) -> Result<String> {
    let base = Path::new(raw)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .trim();
    if base.is_empty() || base == "." || base == ".." {
        return Err(ZylthraError::Export(
            "output filename cannot be empty".into(),
        ));
    }
    let cleaned_raw: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let cleaned = cleaned_raw.trim_start_matches('.').to_string();
    if cleaned.is_empty() {
        return Err(ZylthraError::Export(
            "output filename cannot be empty".into(),
        ));
    }
    let stem_upper = cleaned.split('.').next().unwrap_or("").to_ascii_uppercase();
    if WINDOWS_RESERVED.contains(&stem_upper.as_str()) {
        return Err(ZylthraError::Export(format!(
            "filename '{cleaned}' uses a reserved OS device name"
        )));
    }
    Ok(cleaned)
}

/// Resolve destination path safely within `dir`, verifying no path traversal escapes `dir`.
pub fn safe_export_path(dir: &Path, filename: &str) -> Result<PathBuf> {
    let clean = sanitize_filename(filename)?;
    std::fs::create_dir_all(dir)?;
    let canon_dir = std::fs::canonicalize(dir)?;
    let candidate = canon_dir.join(&clean);
    if !candidate.starts_with(&canon_dir) {
        return Err(ZylthraError::Export(
            "resolved export path escapes target directory".into(),
        ));
    }
    Ok(candidate)
}

/// Crash-safe atomic file write: write to temp file, fsync, then atomically replace target.
pub fn write_bytes_atomic(dest: &Path, bytes: &[u8]) -> Result<()> {
    write_bytes_atomic_impl(dest, bytes, None)
}

/// Crash-safe atomic file write with restricted owner-only permissions (0o600 on Unix) set at creation time.
pub fn write_bytes_atomic_private(dest: &Path, bytes: &[u8]) -> Result<()> {
    write_bytes_atomic_impl(dest, bytes, Some(0o600))
}

fn write_bytes_atomic_impl(dest: &Path, bytes: &[u8], unix_mode: Option<u32>) -> Result<()> {
    let parent = match dest.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    std::fs::create_dir_all(parent)?;

    if let Ok(meta) = std::fs::symlink_metadata(dest) {
        if meta.file_type().is_symlink() {
            return Err(ZylthraError::Export(
                "refusing to overwrite symlinked export destination".into(),
            ));
        }
    }
    let file_name = dest
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("output");
    let short_stem: String = file_name.chars().take(64).collect();
    let tmp_name = format!(
        ".{short_stem}.tmp.{}.{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    );
    let tmp_path = parent.join(tmp_name);

    let write_res = (|| -> Result<()> {
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        if let Some(mode) = unix_mode {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(mode);
        }
        #[cfg(not(unix))]
        let _ = unix_mode;
        let mut file = opts.open(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e);
    }

    if let Err(e) = std::fs::rename(&tmp_path, dest) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(ZylthraError::Io(e));
    }

    Ok(())
}

/// OWASP CSV Formula Injection neutralization.
/// Prepends `'` to strings starting with `=`, `+`, `-`, `@`, `\t`, or `\r` unless it's a pure negative number.
pub fn neutralize_csv_cell(val: &CellValue) -> String {
    match val {
        CellValue::Null => String::new(),
        CellValue::Bool(b) => b.to_string(),
        CellValue::Int(i) => i.to_string(),
        CellValue::Float(_) => val.as_display_string(),
        CellValue::String(s) => {
            let trimmed = s.trim_start_matches(' ');
            if let Some(first) = trimmed.chars().next() {
                if matches!(first, '=' | '+' | '@' | '\t' | '\r' | '\n') {
                    return format!("'{s}");
                }
                if first == '-' && trimmed.parse::<f64>().is_err() {
                    return format!("'{s}");
                }
            }
            s.clone()
        }
    }
}

pub fn export_dataset(
    dest: &Path,
    columns: &[String],
    rows: &[DataRow],
    opts: &ExportOptions,
) -> Result<usize> {
    match opts.format {
        ExportFormat::Csv => {
            let mut wtr = csv::Writer::from_writer(Vec::new());
            let safe_headers: Vec<String> = columns
                .iter()
                .map(|c| {
                    if opts.neutralize_csv_formulas {
                        neutralize_csv_cell(&CellValue::String(c.clone()))
                    } else {
                        c.clone()
                    }
                })
                .collect();
            wtr.write_record(&safe_headers)
                .map_err(|e| ZylthraError::Export(e.to_string()))?;
            for row in rows {
                let record: Vec<String> = row
                    .iter()
                    .map(|(_, v)| {
                        if opts.neutralize_csv_formulas {
                            neutralize_csv_cell(v)
                        } else {
                            v.as_display_string()
                        }
                    })
                    .collect();
                wtr.write_record(&record)
                    .map_err(|e| ZylthraError::Export(e.to_string()))?;
            }
            let bytes = wtr
                .into_inner()
                .map_err(|e| ZylthraError::Export(e.to_string()))?;
            write_bytes_atomic(dest, &bytes)?;
            Ok(bytes.len())
        }
        ExportFormat::Jsonl => {
            let mut buf = Vec::new();
            for row in rows {
                let mut map = serde_json::Map::new();
                for (k, v) in row {
                    map.insert(k.clone(), serde_json::to_value(v)?);
                }
                serde_json::to_writer(&mut buf, &serde_json::Value::Object(map))?;
                buf.push(b'\n');
            }
            write_bytes_atomic(dest, &buf)?;
            Ok(buf.len())
        }
        ExportFormat::Json => {
            let mut arr: Vec<serde_json::Value> = Vec::with_capacity(rows.len());
            for row in rows {
                let mut map = serde_json::Map::new();
                for (k, v) in row {
                    map.insert(k.clone(), serde_json::to_value(v)?);
                }
                arr.push(serde_json::Value::Object(map));
            }
            let bytes = serde_json::to_vec_pretty(&arr)?;
            write_bytes_atomic(dest, &bytes)?;
            Ok(bytes.len())
        }
        ExportFormat::Sql => {
            let table = sanitize_sql_ident(&opts.table_name);
            let col_list: Vec<String> = columns
                .iter()
                .map(|c| format!("\"{}\"", sanitize_sql_ident(c)))
                .collect();
            let mut sql = String::new();
            sql.push_str(&format!("CREATE TABLE IF NOT EXISTS \"{table}\" (\n"));
            for (i, c) in columns.iter().enumerate() {
                let sep = if i + 1 == columns.len() { "" } else { "," };
                sql.push_str(&format!("  \"{}\" TEXT{sep}\n", sanitize_sql_ident(c)));
            }
            sql.push_str(");\n\n");
            for row in rows {
                let vals: Vec<String> = row.iter().map(|(_, v)| sql_literal(v)).collect();
                sql.push_str(&format!(
                    "INSERT INTO \"{table}\" ({}) VALUES ({});\n",
                    col_list.join(", "),
                    vals.join(", ")
                ));
            }
            let bytes = sql.into_bytes();
            write_bytes_atomic(dest, &bytes)?;
            Ok(bytes.len())
        }
        ExportFormat::Sqlite => {
            let parent = match dest.parent() {
                Some(p) if !p.as_os_str().is_empty() => p,
                _ => Path::new("."),
            };
            std::fs::create_dir_all(parent)?;
            let tmp_path = parent.join(format!(".zylthra_export_{}.sqlite", uuid::Uuid::new_v4()));
            let res = (|| -> Result<()> {
                let mut conn = rusqlite::Connection::open(&tmp_path)
                    .map_err(|e| ZylthraError::Export(e.to_string()))?;
                let table = sanitize_sql_ident(&opts.table_name);
                let col_defs: Vec<String> = columns
                    .iter()
                    .enumerate()
                    .map(|(ci, c)| {
                        let affinity = rows
                            .iter()
                            .find_map(|r| match r.get(ci).map(|(_, v)| v) {
                                Some(CellValue::Null) | None => None,
                                Some(v) => Some(v),
                            })
                            .map(|v| match v {
                                CellValue::Int(_) | CellValue::Bool(_) => "INTEGER",
                                CellValue::Float(_) => "REAL",
                                _ => "TEXT",
                            })
                            .unwrap_or("TEXT");
                        format!("\"{}\" {affinity}", sanitize_sql_ident(c))
                    })
                    .collect();
                conn.execute(
                    &format!("CREATE TABLE \"{table}\" ({})", col_defs.join(", ")),
                    [],
                )
                .map_err(|e| ZylthraError::Export(e.to_string()))?;

                let placeholders: Vec<&str> = (0..columns.len()).map(|_| "?").collect();
                let insert_sql = format!(
                    "INSERT INTO \"{table}\" VALUES ({})",
                    placeholders.join(", ")
                );
                let tx = conn
                    .transaction()
                    .map_err(|e| ZylthraError::Export(e.to_string()))?;
                {
                    let mut stmt = tx
                        .prepare(&insert_sql)
                        .map_err(|e| ZylthraError::Export(e.to_string()))?;
                    for row in rows {
                        let params: Vec<rusqlite::types::Value> = row
                            .iter()
                            .map(|(_, v)| match v {
                                CellValue::Null => rusqlite::types::Value::Null,
                                CellValue::Int(i) => rusqlite::types::Value::Integer(*i),
                                CellValue::Float(f) => rusqlite::types::Value::Real(*f),
                                CellValue::Bool(b) => {
                                    rusqlite::types::Value::Integer(if *b { 1 } else { 0 })
                                }
                                CellValue::String(s) => rusqlite::types::Value::Text(s.clone()),
                            })
                            .collect();
                        stmt.execute(rusqlite::params_from_iter(params.iter()))
                            .map_err(|e| ZylthraError::Export(e.to_string()))?;
                    }
                }
                tx.commit()
                    .map_err(|e| ZylthraError::Export(e.to_string()))?;
                Ok(())
            })();
            if let Err(e) = res {
                let _ = std::fs::remove_file(&tmp_path);
                return Err(e);
            }
            if let Err(e) = std::fs::rename(&tmp_path, dest) {
                let _ = std::fs::remove_file(&tmp_path);
                return Err(e.into());
            }
            let size = std::fs::metadata(dest)?.len() as usize;
            Ok(size)
        }
    }
}

fn sanitize_sql_ident(ident: &str) -> String {
    let cleaned: String = ident
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if cleaned.is_empty() {
        "records".into()
    } else {
        cleaned
    }
}

fn sql_literal(v: &CellValue) -> String {
    match v {
        CellValue::Null => "NULL".into(),
        CellValue::Bool(b) => {
            if *b {
                "1".into()
            } else {
                "0".into()
            }
        }
        CellValue::Int(i) => i.to_string(),
        CellValue::Float(f) => {
            if f.is_finite() {
                format!("{f}")
            } else {
                "NULL".into()
            }
        }
        CellValue::String(s) => format!("'{}'", s.replace('\0', "").replace('\'', "''")),
    }
}
