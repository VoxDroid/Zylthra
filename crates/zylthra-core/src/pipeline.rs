use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use crate::error::{Result, ZylthraError};
use crate::generators::{computed, deterministic, pattern, statistical};
use crate::providers::{generate_llm_batch, ExecutionMode, ProviderConfig};
use crate::quality::{profile_dataset, QualityReport};
use crate::schema::{CellValue, ColumnSpec, DataRow, DatasetSchema, GeneratorSpec, TableSpec};
use crate::secrets::SecretString;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProgressEvent {
    pub completed_rows: usize,
    pub total_rows: usize,
    pub rows_per_sec: f64,
    pub elapsed_ms: u64,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenerationOutput {
    pub columns: Vec<String>,
    pub rows: Vec<DataRow>,
    pub quality: QualityReport,
    pub elapsed_ms: u64,
    pub rows_per_sec: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckpointManifest {
    pub run_id: String,
    pub schema_hash: String,
    pub seed: u64,
    pub total_rows: usize,
    pub chunk_size: usize,
    pub completed_chunks: Vec<usize>,
}

/// Topologically sort columns using Kahn's algorithm to detect cycles and determine evaluation order.
pub fn plan_waves(table: &TableSpec) -> Result<Vec<usize>> {
    let n = table.columns.len();
    let name_to_idx: HashMap<&str, usize> = table
        .columns
        .iter()
        .enumerate()
        .map(|(i, c)| (c.name.as_str(), i))
        .collect();

    let mut in_degree = vec![0usize; n];
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];

    for (idx, col) in table.columns.iter().enumerate() {
        for dep in &col.depends_on {
            if let Some(&dep_idx) = name_to_idx.get(dep.as_str()) {
                adj[dep_idx].push(idx);
                in_degree[idx] += 1;
            }
        }
    }

    let mut queue: VecDeque<usize> = in_degree
        .iter()
        .enumerate()
        .filter_map(|(i, &deg)| if deg == 0 { Some(i) } else { None })
        .collect();

    let mut order = Vec::with_capacity(n);
    while let Some(u) = queue.pop_front() {
        order.push(u);
        for &v in &adj[u] {
            in_degree[v] -= 1;
            if in_degree[v] == 0 {
                queue.push_back(v);
            }
        }
    }

    if order.len() != n {
        let cycle_cols: Vec<&str> = in_degree
            .iter()
            .enumerate()
            .filter(|(_, &deg)| deg > 0)
            .map(|(i, _)| table.columns[i].name.as_str())
            .collect();
        return Err(ZylthraError::CyclicDependency(cycle_cols.join(", ")));
    }

    Ok(order)
}

/// Fast synchronous preview (or full offline run) for deterministic/statistical/pattern/computed schemas.
pub fn generate_offline(
    schema: &DatasetSchema,
    row_count: usize,
    seed: u64,
) -> Result<GenerationOutput> {
    if row_count > 1_000_000 {
        return Err(ZylthraError::SchemaValidation(
            "row_count exceeds safety cap of 1,000,000 rows".into(),
        ));
    }
    schema.validate()?;
    let table = schema.primary_table()?;
    let order = plan_waves(table)?;
    let t0 = Instant::now();

    let col_names: Vec<String> = table.columns.iter().map(|c| c.name.clone()).collect();
    let mut rows = Vec::with_capacity(row_count);
    let mut rng = ChaCha8Rng::seed_from_u64(seed);

    for row_idx in 0..row_count {
        let mut row_map: HashMap<String, CellValue> = HashMap::with_capacity(table.columns.len());
        for &col_idx in &order {
            let col = &table.columns[col_idx];
            let val = eval_non_llm_column(col, row_idx, &row_map, &mut rng)?;
            row_map.insert(col.name.clone(), val);
        }
        let ordered: DataRow = col_names
            .iter()
            .map(|name| {
                (
                    name.clone(),
                    row_map.remove(name).unwrap_or(CellValue::Null),
                )
            })
            .collect();
        rows.push(ordered);
    }

    let elapsed_ms = t0.elapsed().as_millis().max(1) as u64;
    let rows_per_sec = (row_count as f64) / (elapsed_ms as f64 / 1000.0);
    let quality = profile_dataset(&col_names, &rows);

    Ok(GenerationOutput {
        columns: col_names,
        rows,
        quality,
        elapsed_ms,
        rows_per_sec: (rows_per_sec * 10.0).round() / 10.0,
    })
}

/// Async 3-pass hybrid generator supporting both offline deterministic columns and provider-agnostic LLM columns,
/// with cancellation, progress callbacks, and optional atomic chunk checkpointing.
#[allow(clippy::too_many_arguments)]
pub async fn generate_hybrid<F>(
    schema: &DatasetSchema,
    row_count: usize,
    seed: u64,
    provider: &ProviderConfig,
    api_key: Option<&SecretString>,
    mode: ExecutionMode,
    cancel: Arc<AtomicBool>,
    checkpoint_dir: Option<&Path>,
    mut on_progress: F,
) -> Result<GenerationOutput>
where
    F: FnMut(ProgressEvent),
{
    if row_count > 1_000_000 {
        return Err(ZylthraError::SchemaValidation(
            "row_count exceeds safety cap of 1,000,000 rows".into(),
        ));
    }
    schema.validate()?;
    let table = schema.primary_table()?;
    let order = plan_waves(table)?;
    let t0 = Instant::now();
    let col_names: Vec<String> = table.columns.iter().map(|c| c.name.clone()).collect();

    let has_llm = schema.has_llm_columns();
    let chunk_size = if has_llm { 10 } else { 2000 };
    let total_chunks = row_count.div_ceil(chunk_size).max(1);
    let schema_hash = schema.schema_hash()?;

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .build()
        .map_err(|e| ZylthraError::Provider {
            provider: provider.id.clone(),
            message: format!("HTTP client init failed: {e}"),
        })?;

    let mut resume_allowed = false;
    if let Some(dir) = checkpoint_dir {
        if let Ok(meta) = std::fs::symlink_metadata(dir) {
            if meta.file_type().is_symlink() {
                return Err(ZylthraError::Storage(
                    "refusing to use symlinked checkpoint directory".into(),
                ));
            }
        }
        std::fs::create_dir_all(dir)?;
        if std::fs::symlink_metadata(dir)?.file_type().is_symlink() {
            return Err(ZylthraError::Storage(
                "refusing to use symlinked checkpoint directory".into(),
            ));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
        let manifest_path = dir.join("manifest.json");
        if manifest_path.exists()
            && !std::fs::symlink_metadata(&manifest_path)?
                .file_type()
                .is_symlink()
        {
            if let Ok(raw) = std::fs::read_to_string(&manifest_path) {
                if let Ok(m) = serde_json::from_str::<CheckpointManifest>(&raw) {
                    if m.schema_hash == schema_hash
                        && m.seed == seed
                        && m.chunk_size == chunk_size
                        && m.total_rows == row_count
                    {
                        resume_allowed = true;
                    }
                }
            }
        }
    }

    let mut all_rows: Vec<DataRow> = Vec::with_capacity(row_count);
    let mut completed_chunks: Vec<usize> = Vec::new();

    for chunk_idx in 0..total_chunks {
        if cancel.load(Ordering::Acquire) {
            return Err(ZylthraError::Cancelled);
        }

        let start_row = chunk_idx * chunk_size;
        let end_row = (start_row + chunk_size).min(row_count);
        if start_row >= end_row {
            break;
        }
        let chunk_len = end_row - start_row;

        // Check if shard already exists for crash-safe resume
        let shard_path: Option<PathBuf> =
            checkpoint_dir.map(|d| d.join(format!("chunk_{chunk_idx:06}.jsonl")));
        if resume_allowed {
            if let Some(sp) = &shard_path {
                if sp.exists() {
                    if let Ok(loaded) = read_jsonl_shard(sp, &col_names) {
                        if loaded.len() == chunk_len {
                            all_rows.extend(loaded);
                            completed_chunks.push(chunk_idx);
                            let elapsed_ms = t0.elapsed().as_millis().max(1) as u64;
                            let rps = (all_rows.len() as f64) / (elapsed_ms as f64 / 1000.0);
                            on_progress(ProgressEvent {
                                completed_rows: all_rows.len(),
                                total_rows: row_count,
                                rows_per_sec: (rps * 10.0).round() / 10.0,
                                elapsed_ms,
                                status: format!("Resumed {}/{} rows", all_rows.len(), row_count),
                            });
                            continue;
                        }
                    }
                }
            }
        }

        // Deterministic per-chunk seed so resume produces identical data
        let chunk_seed = seed.wrapping_add((chunk_idx as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut rng = ChaCha8Rng::seed_from_u64(chunk_seed);

        // Pass 1 & 2: Wave-ordered local + pre-LLM computed
        let mut row_maps: Vec<HashMap<String, CellValue>> =
            vec![HashMap::with_capacity(table.columns.len()); chunk_len];
        let mut llm_cols: Vec<&ColumnSpec> = Vec::new();
        let mut post_llm_computed: Vec<&ColumnSpec> = Vec::new();
        let mut llm_tainted: std::collections::HashSet<String> = std::collections::HashSet::new();

        for &col_idx in &order {
            let col = &table.columns[col_idx];
            let depends_on_tainted = col.depends_on.iter().any(|d| llm_tainted.contains(d));
            match &col.generator {
                GeneratorSpec::Llm { .. } => {
                    llm_tainted.insert(col.name.clone());
                    llm_cols.push(col);
                }
                GeneratorSpec::Computed { .. } if depends_on_tainted => {
                    llm_tainted.insert(col.name.clone());
                    post_llm_computed.push(col);
                }
                _ => {
                    for (local_i, row_map) in row_maps.iter_mut().enumerate() {
                        let global_idx = start_row + local_i;
                        let val = eval_non_llm_column(col, global_idx, row_map, &mut rng)?;
                        row_map.insert(col.name.clone(), val);
                    }
                }
            }
        }

        // Pass 2b: LLM batch generation (if any LLM columns exist)
        if !llm_cols.is_empty() {
            let llm_values = generate_llm_batch(
                &client,
                provider,
                api_key,
                mode,
                &schema.metadata.description,
                &llm_cols,
                &row_maps,
            )
            .await?;
            if llm_values.len() != chunk_len {
                return Err(ZylthraError::Provider {
                    provider: provider.id.clone(),
                    message: format!(
                        "LLM returned {} rows for a {}-row chunk",
                        llm_values.len(),
                        chunk_len
                    ),
                });
            }
            for (row_map, llm_row) in row_maps.iter_mut().zip(llm_values) {
                for (k, v) in llm_row {
                    row_map.insert(k, v);
                }
            }
        }

        // Pass 3: Post-LLM computed columns
        for col in post_llm_computed {
            for (local_i, row_map) in row_maps.iter_mut().enumerate() {
                let global_idx = start_row + local_i;
                let val = eval_non_llm_column(col, global_idx, row_map, &mut rng)?;
                row_map.insert(col.name.clone(), val);
            }
        }

        let mut chunk_rows: Vec<DataRow> = Vec::with_capacity(chunk_len);
        for mut row_map in row_maps {
            let ordered: DataRow = col_names
                .iter()
                .map(|name| {
                    (
                        name.clone(),
                        row_map.remove(name).unwrap_or(CellValue::Null),
                    )
                })
                .collect();
            chunk_rows.push(ordered);
        }

        // Atomic shard + manifest flush if checkpointing enabled
        if let (Some(dir), Some(sp)) = (checkpoint_dir, &shard_path) {
            write_jsonl_shard_atomic(sp, &chunk_rows)?;
            completed_chunks.push(chunk_idx);
            let manifest = CheckpointManifest {
                run_id: dir
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("run")
                    .to_string(),
                schema_hash: schema_hash.clone(),
                seed,
                total_rows: row_count,
                chunk_size,
                completed_chunks: completed_chunks.clone(),
            };
            let manifest_text = serde_json::to_string_pretty(&manifest)?;
            crate::secrets::assert_no_secrets_in_text(&manifest_text)?;
            crate::export::write_bytes_atomic_private(
                &dir.join("manifest.json"),
                manifest_text.as_bytes(),
            )?;
        }

        all_rows.extend(chunk_rows);

        let elapsed_ms = t0.elapsed().as_millis().max(1) as u64;
        let rps = (all_rows.len() as f64) / (elapsed_ms as f64 / 1000.0);
        on_progress(ProgressEvent {
            completed_rows: all_rows.len(),
            total_rows: row_count,
            rows_per_sec: (rps * 10.0).round() / 10.0,
            elapsed_ms,
            status: format!("Generated {}/{} rows", all_rows.len(), row_count),
        });
    }

    let elapsed_ms = t0.elapsed().as_millis().max(1) as u64;
    let rows_per_sec = (all_rows.len() as f64) / (elapsed_ms as f64 / 1000.0);
    let quality = profile_dataset(&col_names, &all_rows);

    Ok(GenerationOutput {
        columns: col_names,
        rows: all_rows,
        quality,
        elapsed_ms,
        rows_per_sec: (rows_per_sec * 10.0).round() / 10.0,
    })
}

fn eval_non_llm_column(
    col: &ColumnSpec,
    row_idx: usize,
    row_map: &HashMap<String, CellValue>,
    rng: &mut ChaCha8Rng,
) -> Result<CellValue> {
    if col.nullable && col.null_rate > 0.0 && rng.random_bool(col.null_rate.clamp(0.0, 1.0)) {
        return Ok(CellValue::Null);
    }

    match &col.generator {
        GeneratorSpec::Sequence {
            start,
            step,
            prefix,
            pad_width,
        } => Ok(deterministic::generate_sequence(
            row_idx,
            *start,
            *step,
            prefix.as_deref(),
            *pad_width,
        )),
        GeneratorSpec::Uuid {} => Ok(deterministic::generate_uuid(rng)),
        GeneratorSpec::Semantic { field } => Ok(deterministic::generate_semantic(*field, rng)),
        GeneratorSpec::Statistical {
            distribution,
            decimals,
        } => statistical::generate_statistical(
            distribution,
            col.dtype,
            &col.constraints,
            *decimals,
            rng,
        ),
        GeneratorSpec::Pattern { regex } => Ok(CellValue::String(pattern::generate_from_pattern(
            regex, rng,
        )?)),
        GeneratorSpec::Computed { expression } => computed::eval_expression(expression, row_map),
        GeneratorSpec::Llm { prompt, .. } => {
            // Offline preview placeholder when user runs pure offline preview on a hybrid schema
            let rendered = crate::providers::render_prompt_template(prompt, row_map);
            let snippet: String = rendered.chars().take(60).collect();
            Ok(CellValue::String(format!("[LLM preview] {snippet}")))
        }
    }
}

fn write_jsonl_shard_atomic(path: &Path, rows: &[DataRow]) -> Result<()> {
    let mut buf = Vec::new();
    for row in rows {
        let mut map = serde_json::Map::new();
        for (k, v) in row {
            map.insert(k.clone(), serde_json::to_value(v)?);
        }
        serde_json::to_writer(&mut buf, &serde_json::Value::Object(map))?;
        buf.push(b'\n');
    }
    let text = String::from_utf8_lossy(&buf);
    crate::secrets::assert_no_secrets_in_text(&text)?;
    crate::export::write_bytes_atomic_private(path, &buf)?;
    Ok(())
}

fn read_jsonl_shard(path: &Path, col_names: &[String]) -> Result<Vec<DataRow>> {
    if std::fs::symlink_metadata(path)?.file_type().is_symlink() {
        return Err(ZylthraError::Storage(
            "refusing to read symlinked checkpoint shard".into(),
        ));
    }
    let content = std::fs::read_to_string(path)?;
    let mut rows = Vec::new();
    for line in content.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let mut obj: serde_json::Map<String, serde_json::Value> = serde_json::from_str(line)?;
        let row: DataRow = col_names
            .iter()
            .map(|name| {
                let cv = obj
                    .remove(name)
                    .and_then(|v| serde_json::from_value(v).ok())
                    .unwrap_or(CellValue::Null);
                (name.clone(), cv)
            })
            .collect();
        rows.push(row);
    }
    Ok(rows)
}
