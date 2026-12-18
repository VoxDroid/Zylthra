use std::path::{Component, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use chrono::Utc;
use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, State};

use zylthra_core::export::{export_dataset, safe_export_path, ExportFormat, ExportOptions};
use zylthra_core::pipeline::{generate_hybrid, generate_offline, GenerationOutput};
use zylthra_core::providers::{
    built_in_providers, detect_local_runtimes, estimate_preflight, ExecutionMode,
    LocalRuntimeStatus, PreflightEstimate, ProviderConfig,
};
use zylthra_core::schema::{starter_templates, DatasetSchema};
use zylthra_core::secrets::{delete_api_key, has_api_key, resolve_api_key, store_api_key};
use zylthra_core::storage::{ProjectStore, RunHistoryRecord, SavedProjectSummary};

struct AppState {
    store: Arc<Mutex<Option<ProjectStore>>>,
    last_preview: Mutex<Option<Arc<GenerationOutput>>>,
    last_output: Mutex<Option<Arc<GenerationOutput>>>,
    active_cancel: Mutex<Option<Arc<AtomicBool>>>,
    running_flag: Arc<AtomicBool>,
}

impl Default for AppState {
    fn default() -> Self {
        let store = match ProjectStore::open_default() {
            Ok(s) => Some(s),
            Err(e) => {
                eprintln!("project store unavailable on startup: {e}");
                None
            }
        };
        Self {
            store: Arc::new(Mutex::new(store)),
            last_preview: Mutex::new(None),
            last_output: Mutex::new(None),
            active_cancel: Mutex::new(None),
            running_flag: Arc::new(AtomicBool::new(false)),
        }
    }
}

#[derive(Debug, Serialize)]
struct ExportResult {
    path: String,
    bytes: usize,
    rows: usize,
}

#[tauri::command]
fn get_starter_templates() -> Vec<DatasetSchema> {
    starter_templates()
}

#[tauri::command]
fn get_providers() -> Vec<ProviderConfig> {
    built_in_providers()
}

#[tauri::command]
async fn scan_local_runtimes(mode: ExecutionMode) -> Vec<LocalRuntimeStatus> {
    detect_local_runtimes(mode).await
}

#[tauri::command]
fn get_preflight_estimate(
    schema: DatasetSchema,
    row_count: usize,
    provider: ProviderConfig,
) -> Result<PreflightEstimate, String> {
    estimate_preflight(&schema, row_count, &provider).map_err(|e| e.to_string())
}

#[tauri::command]
fn validate_schema_cmd(schema: DatasetSchema) -> Result<(), String> {
    schema.validate().map_err(|e| e.to_string())
}

#[tauri::command]
fn export_schema_yaml(schema: DatasetSchema) -> Result<String, String> {
    schema.to_yaml().map_err(|e| e.to_string())
}

#[tauri::command]
fn import_schema_yaml(yaml: String) -> Result<DatasetSchema, String> {
    DatasetSchema::from_yaml(&yaml).map_err(|e| e.to_string())
}

#[tauri::command]
async fn preview_rows(
    schema: DatasetSchema,
    row_count: usize,
    seed: u64,
    state: State<'_, AppState>,
) -> Result<GenerationOutput, String> {
    let clamped = row_count.clamp(1, 50);
    let out = tokio::task::spawn_blocking(move || generate_offline(&schema, clamped, seed))
        .await
        .map_err(|e| format!("preview task failed: {e}"))?
        .map_err(|e| e.to_string())?;
    let arc_out = Arc::new(out.clone());
    *state
        .last_preview
        .lock()
        .map_err(|_| "state lock poisoned".to_string())? = Some(arc_out);
    Ok(out)
}

#[tauri::command]
async fn run_generation(
    app: AppHandle,
    schema: DatasetSchema,
    row_count: usize,
    seed: u64,
    provider: ProviderConfig,
    mode: ExecutionMode,
    state: State<'_, AppState>,
) -> Result<GenerationOutput, String> {
    if state
        .running_flag
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Err("a generation run is already in progress".to_string());
    }

    struct RunGuard(Arc<AtomicBool>);
    impl Drop for RunGuard {
        fn drop(&mut self) {
            self.0.store(false, Ordering::Release);
        }
    }
    let _run_guard = RunGuard(state.running_flag.clone());
    if row_count == 0 || row_count > 1_000_000 {
        return Err("row_count must be between 1 and 1,000,000".to_string());
    }
    let cancel_token = Arc::new(AtomicBool::new(false));
    *state
        .active_cancel
        .lock()
        .map_err(|_| "state lock poisoned".to_string())? = Some(cancel_token.clone());

    let needs_key = schema.has_llm_columns()
        && mode != ExecutionMode::AirGapped
        && provider.kind != zylthra_core::providers::ProviderKind::OfflineOnly
        && !provider.is_local;
    let api_key = if needs_key {
        let provider_id_for_key = provider.id.clone();
        tokio::task::spawn_blocking(move || resolve_api_key(&provider_id_for_key))
            .await
            .map_err(|e| format!("keyring lookup failed: {e}"))?
    } else {
        None
    };

    let out = if !schema.has_llm_columns() {
        let cancel_clone = cancel_token.clone();
        let app_clone = app.clone();
        let schema_clone = schema.clone();
        tokio::task::spawn_blocking(move || {
            if cancel_clone.load(Ordering::Acquire) {
                return Err(zylthra_core::error::ZylthraError::Cancelled);
            }
            let res = generate_offline(&schema_clone, row_count, seed)?;
            let _ = app_clone.emit(
                "zylthra://progress",
                zylthra_core::pipeline::ProgressEvent {
                    completed_rows: res.rows.len(),
                    total_rows: row_count,
                    rows_per_sec: res.rows_per_sec,
                    elapsed_ms: res.elapsed_ms,
                    status: "Completed".to_string(),
                },
            );
            Ok(res)
        })
        .await
        .map_err(|e| format!("generation worker failed: {e}"))?
        .map_err(|e| e.to_string())?
    } else {
        generate_hybrid(
            &schema,
            row_count,
            seed,
            &provider,
            api_key.as_ref(),
            mode,
            cancel_token.clone(),
            None,
            |ev| {
                let _ = app.emit("zylthra://progress", ev);
            },
        )
        .await
        .map_err(|e| e.to_string())?
    };

    let arc_out = Arc::new(out.clone());
    *state
        .last_output
        .lock()
        .map_err(|_| "state lock poisoned".to_string())? = Some(arc_out);
    if let Ok(mut active) = state.active_cancel.lock() {
        *active = None;
    }
    Ok(out)
}

#[tauri::command]
fn cancel_generation(state: State<'_, AppState>) {
    if let Ok(guard) = state.active_cancel.lock() {
        if let Some(flag) = guard.as_ref() {
            flag.store(true, Ordering::Release);
        }
    }
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn export_last_run(
    directory: String,
    filename: String,
    format: ExportFormat,
    table_name: String,
    neutralize_csv_formulas: bool,
    provider_id: String,
    project_name: String,
    state: State<'_, AppState>,
) -> Result<ExportResult, String> {
    let dir_path = PathBuf::from(directory.trim());
    if directory.trim().is_empty()
        || dir_path
            .components()
            .any(|c| matches!(c, Component::ParentDir))
    {
        return Err("export directory must be a valid path without '..' segments".to_string());
    }

    // Clone Arc and immediately drop last_output lock before blocking disk I/O
    let output = {
        let guard = state
            .last_output
            .lock()
            .map_err(|_| "state lock poisoned".to_string())?;
        guard
            .clone()
            .or_else(|| state.last_preview.lock().ok().and_then(|p| p.clone()))
            .ok_or_else(|| "no generated dataset available to export".to_string())?
    };

    let output_for_export = output.clone();
    let table_name_clone = table_name.clone();
    let (dest, bytes) = tokio::task::spawn_blocking(move || {
        let dest = safe_export_path(&dir_path, &filename).map_err(|e| e.to_string())?;
        let bytes = export_dataset(
            &dest,
            &output_for_export.columns,
            &output_for_export.rows,
            &ExportOptions {
                format,
                table_name: table_name_clone,
                neutralize_csv_formulas,
            },
        )
        .map_err(|e| e.to_string())?;
        Ok::<_, String>((dest, bytes))
    })
    .await
    .map_err(|e| format!("export worker failed: {e}"))??;

    let store_arc = state.store.clone();
    let dest_str = dest.display().to_string();
    let row_count = output.rows.len();
    let elapsed_ms = output.elapsed_ms;
    let rec = RunHistoryRecord {
        id: uuid::Uuid::new_v4().to_string(),
        project_name,
        provider_id,
        row_count,
        elapsed_ms,
        output_path: dest_str.clone(),
        format: format!("{format:?}").to_lowercase(),
        created_at: Utc::now().to_rfc3339(),
    };
    tokio::task::spawn_blocking(move || {
        let guard = store_arc
            .lock()
            .map_err(|_| "store lock poisoned".to_string())?;
        if let Some(store) = guard.as_ref() {
            store.record_run(&rec).map_err(|e| e.to_string())?;
        }
        Ok::<_, String>(())
    })
    .await
    .map_err(|e| format!("run history worker failed: {e}"))??;

    Ok(ExportResult {
        path: dest_str,
        bytes,
        rows: row_count,
    })
}

#[tauri::command]
async fn save_project(
    id: String,
    schema: DatasetSchema,
    state: State<'_, AppState>,
) -> Result<SavedProjectSummary, String> {
    let store_arc = state.store.clone();
    tokio::task::spawn_blocking(move || {
        let guard = store_arc
            .lock()
            .map_err(|_| "store lock poisoned".to_string())?;
        let store = guard
            .as_ref()
            .ok_or_else(|| "project store unavailable".to_string())?;
        store.save_project(&id, &schema).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("store worker failed: {e}"))?
}

#[tauri::command]
async fn list_projects(state: State<'_, AppState>) -> Result<Vec<SavedProjectSummary>, String> {
    let store_arc = state.store.clone();
    tokio::task::spawn_blocking(move || {
        let guard = store_arc
            .lock()
            .map_err(|_| "store lock poisoned".to_string())?;
        let store = guard
            .as_ref()
            .ok_or_else(|| "project store unavailable".to_string())?;
        store.list_projects().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("store worker failed: {e}"))?
}

#[tauri::command]
async fn load_project(id: String, state: State<'_, AppState>) -> Result<DatasetSchema, String> {
    let store_arc = state.store.clone();
    tokio::task::spawn_blocking(move || {
        let guard = store_arc
            .lock()
            .map_err(|_| "store lock poisoned".to_string())?;
        let store = guard
            .as_ref()
            .ok_or_else(|| "project store unavailable".to_string())?;
        store.load_project(&id).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("store worker failed: {e}"))?
}

#[tauri::command]
async fn delete_project(id: String, state: State<'_, AppState>) -> Result<(), String> {
    let store_arc = state.store.clone();
    tokio::task::spawn_blocking(move || {
        let guard = store_arc
            .lock()
            .map_err(|_| "store lock poisoned".to_string())?;
        let store = guard
            .as_ref()
            .ok_or_else(|| "project store unavailable".to_string())?;
        store.delete_project(&id).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("store worker failed: {e}"))?
}

#[tauri::command]
async fn list_runs(state: State<'_, AppState>) -> Result<Vec<RunHistoryRecord>, String> {
    let store_arc = state.store.clone();
    tokio::task::spawn_blocking(move || {
        let guard = store_arc
            .lock()
            .map_err(|_| "store lock poisoned".to_string())?;
        let store = guard
            .as_ref()
            .ok_or_else(|| "project store unavailable".to_string())?;
        store.list_runs(50).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("store worker failed: {e}"))?
}

#[tauri::command]
async fn set_provider_key(provider_id: String, api_key: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        if api_key.trim().is_empty() {
            delete_api_key(&provider_id).map_err(|e| e.to_string())
        } else {
            store_api_key(&provider_id, &api_key).map_err(|e| e.to_string())
        }
    })
    .await
    .map_err(|e| format!("keyring worker failed: {e}"))?
}

#[tauri::command]
async fn check_provider_key(provider_id: String) -> Result<bool, String> {
    tokio::task::spawn_blocking(move || has_api_key(&provider_id))
        .await
        .map_err(|e| format!("keyring worker failed: {e}"))
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            get_starter_templates,
            get_providers,
            scan_local_runtimes,
            get_preflight_estimate,
            validate_schema_cmd,
            export_schema_yaml,
            import_schema_yaml,
            preview_rows,
            run_generation,
            cancel_generation,
            export_last_run,
            save_project,
            list_projects,
            load_project,
            delete_project,
            list_runs,
            set_provider_key,
            check_provider_key,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Zylthra");
}
