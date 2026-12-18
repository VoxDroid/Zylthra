import { afterEach, describe, expect, it, vi } from "vitest";
import { BLENDER_ICONS, type IconName } from "./icons/blenderIcons";
import type { DatasetSchema } from "./types";

const invokeMock = vi.fn();
const listenMock = vi.fn();
const saveMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: invokeMock,
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: listenMock,
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  save: saveMock,
}));

import * as api from "./api";

afterEach(() => {
  vi.clearAllMocks();
  delete (globalThis as Record<string, unknown>).window;
});

function withTauriWindow() {
  (globalThis as Record<string, unknown>).window = { __TAURI_INTERNALS__: {} };
}

describe("Zylthra v3 frontend bridge & Blender icons", () => {
  it("exports all 19 Blender-authored 2D smooth-outline icons with strict IconName typing", () => {
    const names = Object.keys(BLENDER_ICONS) as IconName[];
    expect(names.length).toBe(19);
    const brandKey: IconName = "brand";
    expect(BLENDER_ICONS[brandKey].paths.length).toBeGreaterThan(0);
    expect(BLENDER_ICONS.schema.paths.length).toBeGreaterThan(0);
    expect(BLENDER_ICONS.providers.paths.length).toBeGreaterThanOrEqual(2);
    expect(BLENDER_ICONS.quality.paths.length).toBeGreaterThanOrEqual(3);
  });

  it("loads starter templates and runs deterministic seeded previews across all generator kinds", async () => {
    const templates = await api.getStarterTemplates();
    expect(templates.length).toBeGreaterThanOrEqual(3);

    const previewA = await api.previewRows(templates[0], 5, 42);
    const previewB = await api.previewRows(templates[0], 5, 42);
    expect(previewA.rows.length).toBe(5);
    expect(previewA.columns.length).toBe(templates[0].tables[0].columns.length);
    expect(previewA.rows).toEqual(previewB.rows);
    expect(previewA.quality.columns.some((c) => c.numeric !== null)).toBe(true);

    // Exercise ecommerce + hybrid templates (pattern, integer, computed float, llm)
    const ecom = await api.previewRows(templates[1], 5, 108);
    expect(ecom.rows.length).toBe(5);
    const hybrid = await api.runGeneration(templates[2], 5, 77, (await api.getProviders())[0], "air_gapped");
    expect(hybrid.rows.length).toBe(5);

    // Cover uuid, padded sequence without prefix, plain sequence, unknown semantic, date_range, boolean_rate
    const custom: DatasetSchema = {
      schema_version: "3.0",
      metadata: { name: "All Kinds", description: "Coverage fixture", locale: "en_US", tags: [] },
      defaults: { seed: 7, null_rate: 0, row_count: 3 },
      tables: [
        {
          name: "cov",
          primary_key: ["id"],
          columns: [
            { name: "id", dtype: "integer", nullable: false, null_rate: 0, unique: true, description: "", depends_on: [], constraints: {}, generator: { kind: "sequence", start: 1, step: 1, prefix: null, pad_width: 0 } },
            { name: "padded", dtype: "string", nullable: false, null_rate: 0, unique: false, description: "", depends_on: [], constraints: {}, generator: { kind: "sequence", start: 1, step: 1, prefix: null, pad_width: 4 } },
            { name: "uid", dtype: "string", nullable: false, null_rate: 0, unique: true, description: "", depends_on: [], constraints: {}, generator: { kind: "uuid" } },
            { name: "city", dtype: "string", nullable: false, null_rate: 0, unique: false, description: "", depends_on: [], constraints: {}, generator: { kind: "semantic", field: "city" } },
            { name: "day", dtype: "date", nullable: false, null_rate: 0, unique: false, description: "", depends_on: [], constraints: {}, generator: { kind: "statistical", distribution: { type: "date_range", start: "2026-01-01", end: "2026-01-10" } } },
            { name: "flag", dtype: "boolean", nullable: false, null_rate: 0, unique: false, description: "", depends_on: [], constraints: {}, generator: { kind: "statistical", distribution: { type: "boolean_rate", true_probability: 0.5 } } },
          ],
        },
      ],
    };
    const customOut = await api.previewRows(custom, 3, 7);
    expect(customOut.rows.length).toBe(3);
  });

  it("validates duplicate, empty column names, and empty tables", async () => {
    const templates = await api.getStarterTemplates();
    const broken = JSON.parse(JSON.stringify(templates[0]));
    broken.tables[0].columns[1].name = broken.tables[0].columns[0].name;
    await expect(api.validateSchema(broken)).rejects.toThrow(/Duplicate column/);

    broken.tables[0].columns[1].name = "   ";
    await expect(api.validateSchema(broken)).rejects.toThrow(/cannot be empty/);

    broken.tables[0].columns = [];
    await expect(api.validateSchema(broken)).rejects.toThrow(/at least one column/);

    expect(await api.validateSchema(templates[0])).toBe("browser-valid");
  });

  it("computes preflight cost estimates for offline and cloud providers", async () => {
    const templates = await api.getStarterTemplates();
    const providers = await api.getProviders();
    const offline = providers.find((p) => p.id === "offline")!;
    const openai = providers.find((p) => p.id === "openai")!;

    const estOffline = await api.getPreflightEstimate(templates[0], 1000, offline);
    expect(estOffline.llm_columns).toBe(0);
    expect(estOffline.estimated_cost_usd).toBe(0);

    const estCloud = await api.getPreflightEstimate(templates[2], 100, openai);
    expect(estCloud.llm_columns).toBe(1);
    expect(estCloud.estimated_cost_usd).toBeGreaterThan(0);
  });

  it("handles browser fallback helpers: runtimes, cancel, export, import/export YAML, projects, runs, keys", async () => {
    const templates = await api.getStarterTemplates();

    const runtimes = await api.scanLocalRuntimes("local_only");
    expect(runtimes.length).toBe(2);

    const unlisten = await api.listenProgress(() => {});
    unlisten();

    await api.cancelGeneration();

    const picked = await api.pickExportPath("sample.csv", "csv");
    expect(picked).toEqual({ directory: ".", filename: "sample.csv" });

    const exp = await api.exportLastRun({
      directory: ".",
      filename: "sample.csv",
      format: "csv",
      tableName: "t",
      neutralizeCsvFormulas: true,
      providerId: "offline",
      projectName: "Demo",
    });
    expect(exp.path).toBe("./sample.csv");
    expect((await api.listRuns()).length).toBeGreaterThanOrEqual(1);

    const exportedJson = await api.exportSchemaYaml(templates[0]);
    const imported = await api.importSchemaYaml(exportedJson);
    expect(imported.metadata.name).toBe(templates[0].metadata.name);

    await expect(api.importSchemaYaml("not: valid: json")).rejects.toThrow(/JSON schema import only/);
    await expect(api.importSchemaYaml("{}")).rejects.toThrow(/missing 'tables'/);

    const saved = await api.saveProject("test_proj", templates[0]);
    expect(saved.id).toBe("test_proj");
    expect((await api.listProjects()).some((p) => p.id === "test_proj")).toBe(true);
    expect((await api.loadProject("test_proj")).metadata.name).toBe(templates[0].metadata.name);
    await expect(api.loadProject("missing_proj")).rejects.toThrow(/not found/);
    await api.deleteProject("test_proj");
    expect((await api.listProjects()).some((p) => p.id === "test_proj")).toBe(false);

    await api.setProviderKey("openai", "demo-token");
    expect(await api.checkProviderKey("openai")).toBe(true);
    await api.setProviderKey("openai", "");
    expect(await api.checkProviderKey("openai")).toBe(false);
    expect(await api.checkProviderKey("unknown")).toBe(false);
  });

  it("routes all commands through Tauri IPC and native dialog when running inside Tauri", async () => {
    withTauriWindow();
    const templates = [
      {
        schema_version: "3.0",
        metadata: { name: "IPC", description: "", locale: "en_US", tags: [] },
        defaults: { seed: 1, null_rate: 0, row_count: 10 },
        tables: [{ name: "t", primary_key: [], columns: [] }],
      },
    ];
    invokeMock.mockResolvedValue(templates);
    listenMock.mockImplementation(async (_evt, handler) => {
      handler({ payload: { completed_rows: 1, total_rows: 1, rows_per_sec: 100, elapsed_ms: 10, status: "ok" } });
      return () => {};
    });

    const received: unknown[] = [];
    const unlisten = await api.listenProgress((ev) => received.push(ev));
    expect(received.length).toBe(1);
    unlisten();

    saveMock.mockResolvedValueOnce(null);
    expect(await api.pickExportPath("a.csv", "csv")).toBeNull();
    saveMock.mockResolvedValueOnce("plain.csv");
    expect(await api.pickExportPath("a.csv", "csv")).toEqual({ directory: ".", filename: "plain.csv" });
    saveMock.mockResolvedValueOnce("/root.csv");
    expect(await api.pickExportPath("a.csv", "csv")).toEqual({ directory: "/", filename: "root.csv" });
    saveMock.mockResolvedValueOnce("/tmp/dir/data.sqlite");
    expect(await api.pickExportPath("data.sqlite", "sqlite")).toEqual({ directory: "/tmp/dir", filename: "data.sqlite" });

    const prov = {
      id: "offline",
      label: "Offline",
      kind: "offline_only" as const,
      base_url: "",
      model: "v3",
      is_local: true,
      max_concurrency: 1,
      input_cost_per_1m: 0,
      output_cost_per_1m: 0,
    };

    await api.getStarterTemplates();
    await api.getProviders();
    await api.scanLocalRuntimes("air_gapped");
    await api.getPreflightEstimate(templates[0], 10, prov);
    await api.validateSchema(templates[0]);
    await api.previewRows(templates[0], 5, 42);
    await api.runGeneration(templates[0], 10, 42, prov, "air_gapped");
    await api.cancelGeneration();
    await api.exportLastRun({
      directory: "/tmp",
      filename: "out.csv",
      format: "csv",
      tableName: "t",
      neutralizeCsvFormulas: true,
      providerId: "offline",
      projectName: "IPC",
    });
    await api.exportSchemaYaml(templates[0]);
    await api.importSchemaYaml("schema_version: '3.0'");
    await api.saveProject("p1", templates[0]);
    await api.listProjects();
    await api.loadProject("p1");
    await api.deleteProject("p1");
    await api.listRuns();
    await api.setProviderKey("openai", "k");
    await api.checkProviderKey("openai");

    expect(invokeMock).toHaveBeenCalledTimes(18);
  });
});
