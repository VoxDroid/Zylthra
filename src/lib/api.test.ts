import { describe, expect, it } from "vitest";
import { BLENDER_ICONS, type IconName } from "./icons/blenderIcons";
import * as api from "./api";

describe("Zylthra v3 frontend bridge & Blender icons", () => {
  it("exports all 20 Blender-authored 2D smooth-outline icons with strict IconName typing", () => {
    const names = Object.keys(BLENDER_ICONS) as IconName[];
    expect(names.length).toBeGreaterThanOrEqual(20);
    const brandKey: IconName = "brand";
    expect(BLENDER_ICONS[brandKey].paths.length).toBeGreaterThan(0);
    expect(BLENDER_ICONS.schema.paths.length).toBeGreaterThan(0);
    expect(BLENDER_ICONS.providers.paths.length).toBeGreaterThanOrEqual(2);
    expect(BLENDER_ICONS.quality.paths.length).toBeGreaterThanOrEqual(3);
  });

  it("loads starter templates and runs deterministic seeded 5-row preview cleanly", async () => {
    const templates = await api.getStarterTemplates();
    expect(templates.length).toBeGreaterThanOrEqual(3);
    const previewA = await api.previewRows(templates[0], 5, 42);
    const previewB = await api.previewRows(templates[0], 5, 42);
    expect(previewA.rows.length).toBe(5);
    expect(previewA.columns.length).toBe(templates[0].tables[0].columns.length);
    expect(previewA.rows).toEqual(previewB.rows);
    const numericCol = previewA.quality.columns.find((c) => c.numeric !== null);
    expect(numericCol?.numeric?.histogram.length).toBe(10);
  });

  it("validates duplicate and empty column names", async () => {
    const templates = await api.getStarterTemplates();
    const broken = JSON.parse(JSON.stringify(templates[0]));
    broken.tables[0].columns[1].name = broken.tables[0].columns[0].name;
    await expect(api.validateSchema(broken)).rejects.toThrow(/Duplicate column/);

    broken.tables[0].columns[1].name = "   ";
    await expect(api.validateSchema(broken)).rejects.toThrow(/cannot be empty/);
  });

  it("computes preflight cost estimates for offline and cloud providers", async () => {
    const templates = await api.getStarterTemplates();
    const providers = await api.getProviders();
    const offline = providers.find((p) => p.id === "offline")!;
    const openai = providers.find((p) => p.id === "openai")!;

    const estOffline = await api.getPreflightEstimate(templates[0], 1000, offline);
    expect(estOffline.llm_columns).toBe(0);
    expect(estOffline.estimated_cost_usd).toBe(0);

    const hybrid = templates[2];
    const estCloud = await api.getPreflightEstimate(hybrid, 100, openai);
    expect(estCloud.llm_columns).toBe(1);
    expect(estCloud.estimated_cost_usd).toBeGreaterThan(0);
  });

  it("persists projects, run history, and key status in browser fallback mode", async () => {
    const templates = await api.getStarterTemplates();
    const saved = await api.saveProject("test_proj", templates[0]);
    expect(saved.id).toBe("test_proj");

    const list = await api.listProjects();
    expect(list.some((p) => p.id === "test_proj")).toBe(true);

    const loaded = await api.loadProject("test_proj");
    expect(loaded.metadata.name).toBe(templates[0].metadata.name);

    await api.deleteProject("test_proj");
    const afterDel = await api.listProjects();
    expect(afterDel.some((p) => p.id === "test_proj")).toBe(false);

    await api.setProviderKey("openai", "demo-token");
    expect(await api.checkProviderKey("openai")).toBe(true);
    await api.setProviderKey("openai", "");
    expect(await api.checkProviderKey("openai")).toBe(false);
  });
});
