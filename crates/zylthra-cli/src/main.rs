use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use zylthra_core::export::{export_dataset, write_bytes_atomic, ExportFormat, ExportOptions};
use zylthra_core::pipeline::{generate_hybrid, generate_offline};
use zylthra_core::providers::{built_in_providers, ExecutionMode};
use zylthra_core::schema::{migrate_v2_config_json, starter_templates, DatasetSchema};
use zylthra_core::secrets::resolve_api_key;

#[derive(Parser)]
#[command(
    name = "zylthra",
    version,
    about = "Offline-first hybrid synthetic dataset studio CLI"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Clone, Copy, ValueEnum)]
enum CliFormat {
    Csv,
    Jsonl,
    Json,
    Sql,
    Sqlite,
}

impl From<CliFormat> for ExportFormat {
    fn from(value: CliFormat) -> Self {
        match value {
            CliFormat::Csv => ExportFormat::Csv,
            CliFormat::Jsonl => ExportFormat::Jsonl,
            CliFormat::Json => ExportFormat::Json,
            CliFormat::Sql => ExportFormat::Sql,
            CliFormat::Sqlite => ExportFormat::Sqlite,
        }
    }
}

fn infer_format(path: &Path) -> Result<ExportFormat> {
    match path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("csv") => Ok(ExportFormat::Csv),
        Some("jsonl") | Some("ndjson") => Ok(ExportFormat::Jsonl),
        Some("json") => Ok(ExportFormat::Json),
        Some("sql") => Ok(ExportFormat::Sql),
        Some("sqlite") | Some("db") => Ok(ExportFormat::Sqlite),
        Some(other) => bail!("unrecognized output extension '.{other}' (pass --format explicitly)"),
        None => bail!("output path has no extension (pass --format explicitly)"),
    }
}

#[derive(Subcommand)]
enum Commands {
    /// Validate a YAML or JSON v3.0 dataset schema file
    Validate {
        /// Path to the .yaml or .json schema file
        schema: PathBuf,
    },
    /// List built-in starter schema templates
    Templates,
    /// Migrate an exported legacy v2 JSON config into a v3.0 YAML schema (strips plaintext API keys)
    MigrateV2 {
        /// Path to the exported legacy v2 JSON config file
        input: PathBuf,
        /// Destination path for the migrated v3.0 YAML schema
        #[arg(short, long)]
        output: PathBuf,
        /// Optional dataset name (defaults to input filename stem)
        #[arg(long)]
        name: Option<String>,
    },
    /// Generate a synthetic dataset headlessly
    Generate {
        /// Path to the .yaml or .json schema file
        schema: PathBuf,
        /// Destination output file path
        #[arg(short, long)]
        output: PathBuf,
        /// Number of synthetic rows to generate (defaults to schema.defaults.row_count)
        #[arg(short = 'n', long)]
        rows: Option<usize>,
        /// Deterministic RNG seed (defaults to schema.defaults.seed)
        #[arg(short, long)]
        seed: Option<u64>,
        /// Output format (inferred from --output extension when omitted)
        #[arg(short, long, value_enum)]
        format: Option<CliFormat>,
        /// Provider ID (offline, ollama, lmstudio, openai, anthropic, gemini, openrouter, groq)
        #[arg(long, default_value = "offline")]
        provider: String,
        /// Force air-gapped offline execution (renders LLM columns as deterministic placeholders)
        #[arg(long)]
        offline: bool,
        /// Optional directory for atomic JSONL checkpointing and crash-safe resume
        #[arg(long)]
        checkpoint_dir: Option<PathBuf>,
        /// Suppress progress output on stderr
        #[arg(short, long)]
        quiet: bool,
        /// Write JSON quality report to the given path
        #[arg(long)]
        quality_report: Option<PathBuf>,
        /// Override provider model identifier
        #[arg(long)]
        model: Option<String>,
    },
}

fn load_schema(path: &Path) -> Result<DatasetSchema> {
    let raw = std::fs::read_to_string(path)
        .with_context(|| format!("failed to read schema file '{}'", path.display()))?;
    let is_json = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.eq_ignore_ascii_case("json"))
        .unwrap_or(false);
    let schema = if is_json {
        DatasetSchema::from_json(&raw)?
    } else {
        DatasetSchema::from_yaml(&raw)?
    };
    Ok(schema)
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Commands::Validate { schema } => {
            let s = load_schema(&schema)?;
            let table = s.primary_table()?;
            println!(
                "VALID: '{}' ({} columns, hash {})",
                s.metadata.name,
                table.columns.len(),
                &s.schema_hash()?[..12]
            );
        }
        Commands::Templates => {
            for t in starter_templates() {
                let cols = t.primary_table()?.columns.len();
                println!(
                    "- {} ({cols} columns) — {}",
                    t.metadata.name, t.metadata.description
                );
            }
        }
        Commands::MigrateV2 {
            input,
            output,
            name,
        } => {
            let raw = std::fs::read_to_string(&input)
                .with_context(|| format!("failed to read legacy config '{}'", input.display()))?;
            let dataset_name = name.unwrap_or_else(|| {
                input
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Migrated v2 Dataset")
                    .to_string()
            });
            let migrated = migrate_v2_config_json(&dataset_name, &raw)?;
            let yaml = migrated.to_yaml()?;
            write_bytes_atomic(&output, yaml.as_bytes())?;
            println!(
                "MIGRATED: '{}' ({} columns) -> {}",
                migrated.metadata.name,
                migrated.primary_table()?.columns.len(),
                output.display()
            );
        }
        Commands::Generate {
            schema,
            output,
            rows,
            seed,
            format,
            provider,
            offline,
            checkpoint_dir,
            quiet,
            quality_report,
            model,
        } => {
            let s = load_schema(&schema)?;
            let row_count = rows.unwrap_or(s.defaults.row_count);
            if row_count == 0 {
                bail!("--rows must be >= 1");
            }
            let run_seed = seed.unwrap_or(s.defaults.seed);
            let table_name = s.primary_table()?.name.clone();

            let provider_key = provider.to_ascii_lowercase();
            let providers = built_in_providers();
            let mut prov = providers
                .into_iter()
                .find(|p| p.id == provider_key)
                .ok_or_else(|| anyhow::anyhow!("unknown provider '{provider}' (valid: offline, ollama, lmstudio, openai, anthropic, gemini, openrouter, groq)"))?;
            if let Some(m) = model {
                if !m.trim().is_empty() {
                    prov.model = m.trim().to_string();
                }
            }

            if s.has_llm_columns() && provider_key == "offline" && !offline {
                bail!(
                    "schema contains LLM columns: pass --provider <ollama|lmstudio|openai|anthropic|gemini|openrouter|groq> or pass --offline to emit deterministic placeholders"
                );
            }

            let result = if offline || provider_key == "offline" || !s.has_llm_columns() {
                if checkpoint_dir.is_some() && !quiet {
                    eprintln!("note: --checkpoint-dir is only used for hybrid/LLM runs; running offline in-memory");
                }
                generate_offline(&s, row_count, run_seed)?
            } else {
                let mode = if prov.is_local {
                    ExecutionMode::LocalOnly
                } else {
                    ExecutionMode::CloudEnabled
                };
                let api_key = resolve_api_key(&prov.id);
                let cancel = Arc::new(AtomicBool::new(false));
                generate_hybrid(
                    &s,
                    row_count,
                    run_seed,
                    &prov,
                    api_key.as_ref(),
                    mode,
                    cancel,
                    checkpoint_dir.as_deref(),
                    |ev| {
                        if !quiet {
                            eprintln!(
                                "{}: {}/{} rows ({:.0} rows/s)",
                                ev.status, ev.completed_rows, ev.total_rows, ev.rows_per_sec
                            );
                        }
                    },
                )
                .await?
            };

            let export_format = match format {
                Some(f) => ExportFormat::from(f),
                None => infer_format(&output)?,
            };
            let bytes = export_dataset(
                &output,
                &result.columns,
                &result.rows,
                &ExportOptions {
                    format: export_format,
                    table_name,
                    neutralize_csv_formulas: true,
                },
            )?;
            if let Some(qpath) = quality_report {
                let qjson = serde_json::to_string_pretty(&result.quality)?;
                write_bytes_atomic(&qpath, qjson.as_bytes())?;
            }
            println!(
                "Generated {} rows in {}ms ({:.1} rows/s) -> {} ({} bytes)",
                result.rows.len(),
                result.elapsed_ms,
                result.rows_per_sec,
                output.display(),
                bytes
            );
        }
    }
    Ok(())
}
