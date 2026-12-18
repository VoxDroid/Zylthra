import type {
  CellValue,
  DataRow,
  DatasetSchema,
  ExecutionMode,
  ExportFormat,
  ExportResult,
  GenerationOutput,
  LocalRuntimeStatus,
  PreflightEstimate,
  ProgressEvent,
  ProviderConfig,
  RunHistoryRecord,
  SavedProjectSummary,
} from "./types";

function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

async function tauriInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(cmd, args);
}

// In-memory browser fallback store for Vite dev / headless preview
const browserProjects = new Map<string, { summary: SavedProjectSummary; schema: DatasetSchema }>();
const browserRuns: RunHistoryRecord[] = [];
const browserKeys = new Map<string, boolean>();
let browserLastOutput: GenerationOutput | null = null;

// Deterministic browser-mode fallback for Vite dev / headless visual QA
const BROWSER_TEMPLATES: DatasetSchema[] = [
  {
    schema_version: "3.0",
    metadata: {
      name: "SaaS Support Tickets",
      description: "B2B support tickets with SLA metrics, weighted tiers, and computed breach flags",
      locale: "en_US",
      tags: ["saas", "support", "offline-ready"],
    },
    defaults: { seed: 42, null_rate: 0.0, row_count: 500 },
    tables: [
      {
        name: "support_tickets",
        primary_key: ["ticket_id"],
        columns: [
          {
            name: "ticket_id",
            dtype: "string",
            nullable: false,
            null_rate: 0,
            unique: true,
            description: "Formatted ticket identifier",
            depends_on: [],
            constraints: {},
            generator: { kind: "sequence", start: 1001, step: 1, prefix: "TCK-", pad_width: 6 },
          },
          {
            name: "customer_name",
            dtype: "string",
            nullable: false,
            null_rate: 0,
            unique: false,
            description: "Customer full name",
            depends_on: [],
            constraints: {},
            generator: { kind: "semantic", field: "full_name" },
          },
          {
            name: "customer_email",
            dtype: "string",
            nullable: false,
            null_rate: 0,
            unique: false,
            description: "Customer contact email",
            depends_on: [],
            constraints: {},
            generator: { kind: "semantic", field: "email" },
          },
          {
            name: "plan_tier",
            dtype: "category",
            nullable: false,
            null_rate: 0,
            unique: false,
            description: "Subscription plan tier",
            depends_on: [],
            constraints: {},
            generator: {
              kind: "statistical",
              distribution: {
                type: "weighted_choice",
                choices: ["free", "pro", "enterprise"],
                weights: [0.5, 0.35, 0.15],
              },
            },
          },
          {
            name: "response_minutes",
            dtype: "float",
            nullable: true,
            null_rate: 0.02,
            unique: false,
            description: "First-response latency in minutes",
            depends_on: [],
            constraints: { min: 1, max: 1440 },
            generator: {
              kind: "statistical",
              distribution: { type: "lognormal", mean: 3.1, sigma: 0.85 },
              decimals: 1,
            },
          },
          {
            name: "sla_breached",
            dtype: "boolean",
            nullable: false,
            null_rate: 0,
            unique: false,
            description: "True when response exceeds plan SLA",
            depends_on: ["plan_tier", "response_minutes"],
            constraints: {},
            generator: {
              kind: "computed",
              expression: "if(plan_tier == 'enterprise', response_minutes > 30, response_minutes > 120)",
            },
          },
          {
            name: "created_at",
            dtype: "datetime",
            nullable: false,
            null_rate: 0,
            unique: false,
            description: "Ticket creation timestamp",
            depends_on: [],
            constraints: {},
            generator: {
              kind: "statistical",
              distribution: {
                type: "datetime_range",
                start: "2026-01-01T00:00:00Z",
                end: "2026-12-18T00:00:00Z",
              },
            },
          },
        ],
      },
    ],
  },
  {
    schema_version: "3.0",
    metadata: {
      name: "E-Commerce Orders",
      description: "Order ledger with SKUs, quantities, pricing, and derived net totals",
      locale: "en_US",
      tags: ["retail", "ecommerce"],
    },
    defaults: { seed: 108, null_rate: 0, row_count: 1000 },
    tables: [
      {
        name: "orders",
        primary_key: ["order_id"],
        columns: [
          {
            name: "order_id",
            dtype: "string",
            nullable: false,
            null_rate: 0,
            unique: true,
            description: "Unique order reference",
            depends_on: [],
            constraints: {},
            generator: { kind: "sequence", start: 50000, step: 1, prefix: "ORD-", pad_width: 7 },
          },
          {
            name: "sku",
            dtype: "string",
            nullable: false,
            null_rate: 0,
            unique: false,
            description: "Regex-constrained product SKU",
            depends_on: [],
            constraints: {},
            generator: { kind: "pattern", regex: "[A-Z]{2}-[0-9]{4}-[A-Z]{2}" },
          },
          {
            name: "unit_price",
            dtype: "float",
            nullable: false,
            null_rate: 0,
            unique: false,
            description: "Item price in USD",
            depends_on: [],
            constraints: { min: 4.99, max: 1299.99 },
            generator: {
              kind: "statistical",
              distribution: { type: "lognormal", mean: 3.6, sigma: 0.7 },
              decimals: 2,
            },
          },
          {
            name: "quantity",
            dtype: "integer",
            nullable: false,
            null_rate: 0,
            unique: false,
            description: "Units ordered",
            depends_on: [],
            constraints: { min: 1, max: 12 },
            generator: { kind: "statistical", distribution: { type: "poisson", lambda: 2.2 } },
          },
          {
            name: "order_total",
            dtype: "float",
            nullable: false,
            null_rate: 0,
            unique: false,
            description: "Computed line total",
            depends_on: ["unit_price", "quantity"],
            constraints: {},
            generator: { kind: "computed", expression: "round(unit_price * quantity, 2)" },
          },
        ],
      },
    ],
  },
  {
    schema_version: "3.0",
    metadata: {
      name: "Hybrid AI Product Reviews",
      description: "Deterministic metadata paired with an LLM-generated review conditioned on rating",
      locale: "en_US",
      tags: ["hybrid-llm", "nlp"],
    },
    defaults: { seed: 77, null_rate: 0, row_count: 50 },
    tables: [
      {
        name: "product_reviews",
        primary_key: ["review_id"],
        columns: [
          {
            name: "review_id",
            dtype: "integer",
            nullable: false,
            null_rate: 0,
            unique: true,
            description: "Sequential review ID",
            depends_on: [],
            constraints: {},
            generator: { kind: "sequence", start: 1, step: 1, prefix: null, pad_width: 0 },
          },
          {
            name: "reviewer",
            dtype: "string",
            nullable: false,
            null_rate: 0,
            unique: false,
            description: "Reviewer full name",
            depends_on: [],
            constraints: {},
            generator: { kind: "semantic", field: "full_name" },
          },
          {
            name: "rating",
            dtype: "category",
            nullable: false,
            null_rate: 0,
            unique: false,
            description: "1-5 star rating",
            depends_on: [],
            constraints: {},
            generator: {
              kind: "statistical",
              distribution: {
                type: "weighted_choice",
                choices: ["5", "4", "3", "2", "1"],
                weights: [0.42, 0.28, 0.14, 0.09, 0.07],
              },
            },
          },
          {
            name: "review_text",
            dtype: "string",
            nullable: false,
            null_rate: 0,
            unique: false,
            description: "LLM-authored review conditioned on rating",
            depends_on: ["rating"],
            constraints: {},
            generator: {
              kind: "llm",
              prompt: "Write a concise 1-2 sentence customer review earning {{rating}}/5 stars.",
              max_tokens: 96,
              temperature: 0.75,
            },
          },
        ],
      },
    ],
  },
];

const BROWSER_PROVIDERS: ProviderConfig[] = [
  {
    id: "offline",
    label: "Offline Local Engine",
    kind: "offline_only",
    base_url: "",
    model: "deterministic-v3",
    is_local: true,
    max_concurrency: 1,
    input_cost_per_1m: 0,
    output_cost_per_1m: 0,
  },
  {
    id: "ollama",
    label: "Ollama (Local)",
    kind: "ollama",
    base_url: "http://127.0.0.1:11434",
    model: "qwen2.5:7b",
    is_local: true,
    max_concurrency: 2,
    input_cost_per_1m: 0,
    output_cost_per_1m: 0,
  },
  {
    id: "lmstudio",
    label: "LM Studio (Local)",
    kind: "open_ai_compat",
    base_url: "http://127.0.0.1:1234/v1",
    model: "local-model",
    is_local: true,
    max_concurrency: 2,
    input_cost_per_1m: 0,
    output_cost_per_1m: 0,
  },
  {
    id: "openai",
    label: "OpenAI",
    kind: "open_ai_compat",
    base_url: "https://api.openai.com/v1",
    model: "gpt-4.1-mini",
    is_local: false,
    max_concurrency: 6,
    input_cost_per_1m: 0.4,
    output_cost_per_1m: 1.6,
  },
  {
    id: "anthropic",
    label: "Anthropic",
    kind: "anthropic",
    base_url: "https://api.anthropic.com",
    model: "claude-haiku-4-5",
    is_local: false,
    max_concurrency: 4,
    input_cost_per_1m: 0.8,
    output_cost_per_1m: 4.0,
  },
  {
    id: "gemini",
    label: "Google Gemini",
    kind: "gemini",
    base_url: "https://generativelanguage.googleapis.com",
    model: "gemini-2.5-flash",
    is_local: false,
    max_concurrency: 6,
    input_cost_per_1m: 0.15,
    output_cost_per_1m: 0.6,
  },
  {
    id: "openrouter",
    label: "OpenRouter",
    kind: "open_ai_compat",
    base_url: "https://openrouter.ai/api/v1",
    model: "openai/gpt-4.1-mini",
    is_local: false,
    max_concurrency: 6,
    input_cost_per_1m: 0.4,
    output_cost_per_1m: 1.6,
  },
];

function mulberry32(seed: number): () => number {
  let a = (seed | 0) >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function mockPreview(schema: DatasetSchema, rowCount: number, seed: number): GenerationOutput {
  const table = schema.tables[0];
  const columns = table.columns.map((c) => c.name);
  const names = [
    "Nora Halvorsen",
    "Marcus Okafor",
    "Sora Takahashi",
    "Priya Patel",
    "Lukas Lindqvist",
    "Amara Moreau",
  ];
  const tiers = ["free", "pro", "enterprise"];
  const rng = mulberry32(seed);
  const rows: DataRow[] = [];

  for (let i = 0; i < rowCount; i++) {
    const row: DataRow = [];
    const tier = tiers[Math.floor(rng() * tiers.length)];
    const respMins = Number((8 + rng() * 210).toFixed(1));
    let rowPerson = names[Math.floor(rng() * names.length)];
    for (const col of table.columns) {
      let val: CellValue = "";
      if (col.generator.kind === "sequence") {
        const n = col.generator.start + i * col.generator.step;
        const padded =
          col.generator.pad_width > 0 ? String(n).padStart(col.generator.pad_width, "0") : String(n);
        val = col.generator.prefix
          ? `${col.generator.prefix}${padded}`
          : col.generator.pad_width > 0
            ? padded
            : n;
      } else if (col.generator.kind === "uuid") {
        const hex = Math.floor(rng() * 0xffffffff)
          .toString(16)
          .padStart(8, "0");
        val = `${hex}-9a1e-4d2b-8c3f-${String(100000000000 + i)}`;
      } else if (col.generator.kind === "semantic") {
        if (col.generator.field === "email") {
          const slug = rowPerson.toLowerCase().replace(" ", ".");
          val = `${slug}${10 + i}@northstar.example`;
        } else if (col.generator.field === "full_name") {
          rowPerson = names[Math.floor(rng() * names.length)];
          val = rowPerson;
        } else {
          val = `${col.generator.field}_${i + 1}`;
        }
      } else if (col.generator.kind === "statistical") {
        const d = col.generator.distribution;
        if (d.type === "weighted_choice") {
          val = d.choices[Math.floor(rng() * d.choices.length)] ?? tier;
        } else if (d.type === "datetime_range") {
          const month = String((i % 9) + 1).padStart(2, "0");
          const day = String((i % 20) + 10).padStart(2, "0");
          val = `2026-${month}-${day}T09:15:00Z`;
        } else if (d.type === "date_range") {
          const month = String((i % 9) + 1).padStart(2, "0");
          const day = String((i % 20) + 10).padStart(2, "0");
          val = `2026-${month}-${day}`;
        } else if (d.type === "boolean_rate") {
          val = rng() < d.true_probability;
        } else {
          val = col.dtype === "integer" ? Math.max(1, Math.round(respMins % 12)) : respMins;
        }
      } else if (col.generator.kind === "pattern") {
        val = `ZX-${1000 + i * 7}-AB`;
      } else if (col.generator.kind === "computed") {
        val =
          col.dtype === "boolean"
            ? respMins > (tier === "enterprise" ? 30 : 120)
            : Number((respMins * 2).toFixed(2));
      } else if (col.generator.kind === "llm") {
        val = `[LLM preview] ${col.generator.prompt.slice(0, 56)}`;
      }
      row.push([col.name, val]);
    }
    rows.push(row);
  }

  const out: GenerationOutput = {
    columns,
    rows,
    elapsed_ms: 4,
    rows_per_sec: Math.round((rowCount / 0.004) * 10) / 10,
    quality: {
      total_rows: rows.length,
      column_count: columns.length,
      duplicate_rows: 0,
      columns: columns.map((name, idx) => {
        const vals = rows.map((r) => r[idx]?.[1] ?? null);
        const nullCount = vals.filter((v) => v === null).length;
        const nonNull = vals.filter((v) => v !== null);
        const distinct = new Set(nonNull.map((v) => String(v))).size;
        const nums = nonNull.filter((v): v is number => typeof v === "number").sort((a, b) => a - b);
        let numeric = null;
        if (nums.length > 0 && nums.length === nonNull.length) {
          const min = nums[0];
          const max = nums[nums.length - 1];
          const mean = nums.reduce((a, b) => a + b, 0) / nums.length;
          const p05 = nums[Math.floor(nums.length * 0.05)];
          const p50 = nums[Math.floor(nums.length * 0.5)];
          const p95 = nums[Math.min(nums.length - 1, Math.floor(nums.length * 0.95))];
          const hist = new Array<number>(10).fill(0);
          const span = Math.max(1e-9, max - min);
          for (const n of nums) {
            const bin = Math.min(9, Math.floor(((n - min) / span) * 10));
            hist[bin] += 1;
          }
          numeric = {
            min: Number(min.toFixed(2)),
            max: Number(max.toFixed(2)),
            mean: Number(mean.toFixed(2)),
            std_dev: 0,
            p05: Number(p05.toFixed(2)),
            p50: Number(p50.toFixed(2)),
            p95: Number(p95.toFixed(2)),
            histogram: hist,
          };
        }
        const counts = new Map<string, number>();
        for (const v of nonNull) {
          const k = String(v);
          counts.set(k, (counts.get(k) ?? 0) + 1);
        }
        const top_values = [...counts.entries()]
          .sort((a, b) => b[1] - a[1])
          .slice(0, 5)
          .map(([value, count]) => ({
            value,
            count,
            share_pct: Math.round((count / Math.max(1, rows.length)) * 1000) / 10,
          }));
        return {
          name,
          null_count: nullCount,
          null_rate_pct: Math.round((nullCount / Math.max(1, rows.length)) * 1000) / 10,
          distinct_count: distinct,
          uniqueness_pct: Math.round((distinct / Math.max(1, rows.length)) * 1000) / 10,
          top_values,
          numeric,
          min_len: 3,
          mean_len: 12,
          max_len: 28,
        };
      }),
    },
  };
  browserLastOutput = out;
  return out;
}

export async function listenProgress(cb: (ev: ProgressEvent) => void): Promise<() => void> {
  if (!isTauri()) return () => {};
  const { listen } = await import("@tauri-apps/api/event");
  const unlisten = await listen<ProgressEvent>("zylthra://progress", (event) => {
    cb(event.payload);
  });
  return unlisten;
}

export async function pickExportPath(
  defaultFilename: string,
  format: ExportFormat
): Promise<{ directory: string; filename: string } | null> {
  if (!isTauri()) {
    return { directory: ".", filename: defaultFilename };
  }
  const { save } = await import("@tauri-apps/plugin-dialog");
  const ext = format === "sqlite" ? "sqlite" : format;
  const selected = await save({
    defaultPath: defaultFilename,
    filters: [{ name: format.toUpperCase(), extensions: [ext] }],
  });
  if (!selected) return null;
  const normalized = selected.replace(/\\/g, "/");
  const slash = normalized.lastIndexOf("/");
  if (slash < 0) {
    return { directory: ".", filename: normalized };
  }
  if (slash === 0) {
    return { directory: "/", filename: normalized.slice(1) };
  }
  return {
    directory: normalized.slice(0, slash),
    filename: normalized.slice(slash + 1),
  };
}

export async function getStarterTemplates(): Promise<DatasetSchema[]> {
  if (isTauri()) return tauriInvoke("get_starter_templates");
  return JSON.parse(JSON.stringify(BROWSER_TEMPLATES));
}

export async function getProviders(): Promise<ProviderConfig[]> {
  if (isTauri()) return tauriInvoke("get_providers");
  return JSON.parse(JSON.stringify(BROWSER_PROVIDERS));
}

export async function scanLocalRuntimes(mode: ExecutionMode): Promise<LocalRuntimeStatus[]> {
  if (isTauri()) return tauriInvoke("scan_local_runtimes", { mode });
  return [
    { id: "ollama", label: "Ollama (Local)", base_url: "http://127.0.0.1:11434", online: false, latency_ms: null, models: [] },
    { id: "lmstudio", label: "LM Studio (Local)", base_url: "http://127.0.0.1:1234/v1", online: false, latency_ms: null, models: [] },
  ];
}

export async function getPreflightEstimate(
  schema: DatasetSchema,
  rowCount: number,
  provider: ProviderConfig
): Promise<PreflightEstimate> {
  if (isTauri()) return tauriInvoke("get_preflight_estimate", { schema, rowCount, provider });
  const cols = schema.tables[0]?.columns ?? [];
  const llmCols = cols.filter((c) => c.generator.kind === "llm").length;
  const compCols = cols.filter((c) => c.generator.kind === "computed").length;
  const localCols = cols.length - llmCols - compCols;
  const estIn = llmCols * rowCount * 48;
  const estOut = llmCols * rowCount * 96;
  const estCost =
    (estIn / 1_000_000) * provider.input_cost_per_1m +
    (estOut / 1_000_000) * provider.output_cost_per_1m;
  return {
    row_count: rowCount,
    local_columns: localCols,
    llm_columns: llmCols,
    computed_columns: compCols,
    estimated_input_tokens: estIn,
    estimated_output_tokens: estOut,
    estimated_cost_usd: Math.round(estCost * 10000) / 10000,
    estimated_seconds: llmCols === 0 ? 0.1 : Math.round((rowCount / 10) * 1.4 * 10) / 10,
  };
}

export async function validateSchema(schema: DatasetSchema): Promise<string> {
  if (isTauri()) return tauriInvoke("validate_schema_cmd", { schema });
  const cols = schema.tables[0]?.columns ?? [];
  if (cols.length === 0) throw new Error("Table must contain at least one column");
  const seen = new Set<string>();
  for (const c of cols) {
    if (!c.name.trim()) throw new Error("Column name cannot be empty");
    if (seen.has(c.name)) throw new Error(`Duplicate column name '${c.name}'`);
    seen.add(c.name);
  }
  return "browser-valid";
}

export async function previewRows(
  schema: DatasetSchema,
  rowCount: number,
  seed: number
): Promise<GenerationOutput> {
  if (isTauri()) return tauriInvoke("preview_rows", { schema, rowCount, seed });
  return mockPreview(schema, Math.min(rowCount, 50), seed);
}

export async function runGeneration(
  schema: DatasetSchema,
  rowCount: number,
  seed: number,
  provider: ProviderConfig,
  mode: ExecutionMode
): Promise<GenerationOutput> {
  if (isTauri()) return tauriInvoke("run_generation", { schema, rowCount, seed, provider, mode });
  return mockPreview(schema, Math.min(rowCount, 250), seed);
}

export async function cancelGeneration(): Promise<void> {
  if (isTauri()) return tauriInvoke("cancel_generation");
}

export async function exportLastRun(params: {
  directory: string;
  filename: string;
  format: ExportFormat;
  tableName: string;
  neutralizeCsvFormulas: boolean;
  providerId: string;
  projectName: string;
}): Promise<ExportResult> {
  if (isTauri()) return tauriInvoke("export_last_run", params);
  const rows = browserLastOutput?.rows.length ?? 0;
  const path = `${params.directory}/${params.filename}`;
  browserRuns.unshift({
    id: `run_${browserRuns.length + 1}`,
    project_name: params.projectName,
    provider_id: params.providerId,
    row_count: rows,
    format: params.format,
    output_path: path,
    elapsed_ms: browserLastOutput?.elapsed_ms ?? 4,
    created_at: new Date().toISOString(),
  });
  return { path, bytes: Math.max(128, rows * 64), rows };
}

export async function exportSchemaYaml(schema: DatasetSchema): Promise<string> {
  if (isTauri()) return tauriInvoke("export_schema_yaml", { schema });
  return JSON.stringify(schema, null, 2);
}

export async function importSchemaYaml(yaml: string): Promise<DatasetSchema> {
  if (isTauri()) return tauriInvoke("import_schema_yaml", { yaml });
  let parsed: unknown;
  try {
    parsed = JSON.parse(yaml);
  } catch {
    throw new Error("Browser fallback supports JSON schema import only; use the desktop app for YAML.");
  }
  if (!parsed || typeof parsed !== "object" || !Array.isArray((parsed as DatasetSchema).tables)) {
    throw new Error("Invalid schema structure: missing 'tables' array");
  }
  await validateSchema(parsed as DatasetSchema);
  return parsed as DatasetSchema;
}

export async function saveProject(id: string, schema: DatasetSchema): Promise<SavedProjectSummary> {
  if (isTauri()) return tauriInvoke("save_project", { id, schema });
  const summary: SavedProjectSummary = {
    id,
    name: schema.metadata.name,
    description: schema.metadata.description,
    column_count: schema.tables[0]?.columns.length ?? 0,
    updated_at: new Date().toISOString(),
  };
  browserProjects.set(id, { summary, schema: JSON.parse(JSON.stringify(schema)) });
  return summary;
}

export async function listProjects(): Promise<SavedProjectSummary[]> {
  if (isTauri()) return tauriInvoke("list_projects");
  return [...browserProjects.values()].map((v) => v.summary);
}

export async function loadProject(id: string): Promise<DatasetSchema> {
  if (isTauri()) return tauriInvoke("load_project", { id });
  const found = browserProjects.get(id);
  if (!found) throw new Error(`Project '${id}' not found`);
  return JSON.parse(JSON.stringify(found.schema));
}

export async function deleteProject(id: string): Promise<void> {
  if (isTauri()) return tauriInvoke("delete_project", { id });
  browserProjects.delete(id);
}

export async function listRuns(): Promise<RunHistoryRecord[]> {
  if (isTauri()) return tauriInvoke("list_runs");
  return [...browserRuns];
}

export async function setProviderKey(providerId: string, apiKey: string): Promise<void> {
  if (isTauri()) return tauriInvoke("set_provider_key", { providerId, apiKey });
  browserKeys.set(providerId, apiKey.trim().length > 0);
}

export async function checkProviderKey(providerId: string): Promise<boolean> {
  if (isTauri()) return tauriInvoke("check_provider_key", { providerId });
  return browserKeys.get(providerId) ?? false;
}
