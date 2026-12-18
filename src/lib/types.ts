export type ThemeName = "graphite" | "paper" | "nordic";
export type WorkspaceId = "schema" | "grid" | "console" | "providers" | "library";
export type ExecutionMode = "air_gapped" | "local_only" | "cloud_enabled";
export type ProviderKind = "offline_only" | "open_ai_compat" | "ollama" | "anthropic" | "gemini";
export type ColumnDtype = "string" | "integer" | "float" | "boolean" | "category" | "date" | "datetime";
export type ExportFormat = "csv" | "jsonl" | "json" | "sql" | "sqlite";

export type SemanticField =
  | "first_name"
  | "last_name"
  | "full_name"
  | "email"
  | "phone"
  | "company"
  | "job_title"
  | "country"
  | "city"
  | "street_address"
  | "ipv4"
  | "url"
  | "currency_code"
  | "iban"
  | "sku";

export type DistributionSpec =
  | { type: "uniform"; min: number; max: number }
  | { type: "normal"; mean: number; std_dev: number }
  | { type: "lognormal"; mean: number; sigma: number }
  | { type: "exponential"; lambda: number }
  | { type: "poisson"; lambda: number }
  | { type: "weighted_choice"; choices: string[]; weights: number[] }
  | { type: "boolean_rate"; true_probability: number }
  | { type: "date_range"; start: string; end: string }
  | { type: "datetime_range"; start: string; end: string };

export type GeneratorSpec =
  | { kind: "sequence"; start: number; step: number; prefix?: string | null; pad_width: number }
  | { kind: "uuid" }
  | { kind: "semantic"; field: SemanticField }
  | { kind: "statistical"; distribution: DistributionSpec; decimals?: number | null }
  | { kind: "pattern"; regex: string }
  | { kind: "computed"; expression: string }
  | { kind: "llm"; prompt: string; max_tokens: number; temperature: number; categories?: string[] | null };

export interface ColumnConstraints {
  min?: number | null;
  max?: number | null;
}

export interface ColumnSpec {
  name: string;
  dtype: ColumnDtype;
  nullable: boolean;
  null_rate: number;
  unique: boolean;
  description: string;
  depends_on: string[];
  constraints: ColumnConstraints;
  generator: GeneratorSpec;
}

export interface TableSpec {
  name: string;
  primary_key: string[];
  columns: ColumnSpec[];
}

export interface DatasetSchema {
  schema_version: string;
  metadata: {
    name: string;
    description: string;
    locale: string;
    tags: string[];
  };
  defaults: {
    seed: number;
    null_rate: number;
    row_count: number;
  };
  tables: TableSpec[];
}

export interface ProviderConfig {
  id: string;
  label: string;
  kind: ProviderKind;
  base_url: string;
  model: string;
  is_local: boolean;
  max_concurrency: number;
  input_cost_per_1m: number;
  output_cost_per_1m: number;
}

export interface LocalRuntimeStatus {
  id: string;
  label: string;
  base_url: string;
  online: boolean;
  latency_ms: number | null;
  models: string[];
}

export interface PreflightEstimate {
  row_count: number;
  local_columns: number;
  llm_columns: number;
  computed_columns: number;
  estimated_input_tokens: number;
  estimated_output_tokens: number;
  estimated_cost_usd: number;
  estimated_seconds: number;
}

export type CellValue = null | boolean | number | string;
export type DataRow = [string, CellValue][];

export interface NumericStats {
  min: number;
  max: number;
  mean: number;
  std_dev: number;
  p05: number;
  p50: number;
  p95: number;
  histogram: number[];
}

export interface ColumnQuality {
  name: string;
  null_count: number;
  null_rate_pct: number;
  distinct_count: number;
  uniqueness_pct: number;
  top_values: { value: string; count: number; share_pct: number }[];
  numeric: NumericStats | null;
  min_len: number | null;
  mean_len: number | null;
  max_len: number | null;
}

export interface QualityReport {
  total_rows: number;
  column_count: number;
  duplicate_rows: number;
  columns: ColumnQuality[];
}

export interface GenerationOutput {
  columns: string[];
  rows: DataRow[];
  quality: QualityReport;
  elapsed_ms: number;
  rows_per_sec: number;
}

export interface ProgressEvent {
  completed_rows: number;
  total_rows: number;
  rows_per_sec: number;
  elapsed_ms: number;
  status: string;
}

export interface SavedProjectSummary {
  id: string;
  name: string;
  description: string;
  column_count: number;
  updated_at: string;
}

export interface RunHistoryRecord {
  id: string;
  project_name: string;
  provider_id: string;
  row_count: number;
  elapsed_ms: number;
  output_path: string;
  format: string;
  created_at: string;
}

export interface ExportResult {
  path: string;
  bytes: number;
  rows: number;
}
