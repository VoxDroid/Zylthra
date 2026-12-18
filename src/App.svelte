<script lang="ts">
  import { onMount } from "svelte";
  import Icon from "./lib/components/Icon.svelte";
  import SchemaStudio from "./lib/components/SchemaStudio.svelte";
  import DataGrid from "./lib/components/DataGrid.svelte";
  import GenerationConsole from "./lib/components/GenerationConsole.svelte";
  import ProviderHub from "./lib/components/ProviderHub.svelte";
  import ProjectLibrary from "./lib/components/ProjectLibrary.svelte";
  import * as api from "./lib/api";
  import type {
    DatasetSchema,
    ExecutionMode,
    ExportFormat,
    GenerationOutput,
    LocalRuntimeStatus,
    PreflightEstimate,
    ProgressEvent,
    ProviderConfig,
    RunHistoryRecord,
    SavedProjectSummary,
    ThemeName,
    WorkspaceId,
  } from "./lib/types";

  const THEMES: ThemeName[] = ["graphite", "paper", "nordic"];

  let theme = $state<ThemeName>("graphite");
  let workspace = $state<WorkspaceId>("schema");
  let templates = $state<DatasetSchema[]>([]);
  let schema = $state<DatasetSchema | null>(null);
  let rowCount = $state(500);
  let seed = $state(42);

  let providers = $state<ProviderConfig[]>([]);
  let activeProviderId = $state("offline");
  let executionMode = $state<ExecutionMode>("air_gapped");
  let localRuntimes = $state<LocalRuntimeStatus[]>([]);
  let keyStatus = $state<Record<string, boolean>>({});

  let estimate = $state<PreflightEstimate | null>(null);
  let validationError = $state<string | null>(null);
  let output = $state.raw<GenerationOutput | null>(null);
  let progress = $state<ProgressEvent | null>(null);
  let running = $state(false);

  let projects = $state<SavedProjectSummary[]>([]);
  let runs = $state<RunHistoryRecord[]>([]);
  let yamlText = $state("");
  let logs = $state<{ ts: string; level: "info" | "ok" | "err"; msg: string }[]>([]);
  let toast = $state<string | null>(null);
  let toastTimer: ReturnType<typeof setTimeout> | null = null;

  let activeProvider = $derived(
    providers.find((p) => p.id === activeProviderId) ?? providers[0]
  );

  function addLog(level: "info" | "ok" | "err", msg: string) {
    const ts = new Date().toTimeString().slice(0, 8);
    logs = [...logs.slice(-149), { ts, level, msg }];
  }

  function showToast(msg: string) {
    if (toastTimer) clearTimeout(toastTimer);
    toast = msg;
    toastTimer = setTimeout(() => {
      toast = null;
      toastTimer = null;
    }, 3200);
  }

  function cycleTheme() {
    const idx = (THEMES.indexOf(theme) + 1) % THEMES.length;
    theme = THEMES[idx];
    document.documentElement.setAttribute("data-theme", theme);
    try {
      localStorage.setItem("zylthra-theme", theme);
    } catch {
      // ignore storage quota/privacy mode
    }
  }

  async function refreshValidationAndEstimate() {
    if (!schema || !activeProvider) return;
    try {
      await api.validateSchema(schema);
      validationError = null;
    } catch (e) {
      validationError = String(e);
    }
    try {
      estimate = await api.getPreflightEstimate(schema, rowCount, activeProvider);
    } catch {
      estimate = null;
    }
  }

  function handleExecutionModeChange(nextMode: ExecutionMode) {
    executionMode = nextMode;
    const current = providers.find((p) => p.id === activeProviderId);
    const blocked =
      current &&
      ((nextMode === "air_gapped" && current.kind !== "offline_only") ||
        (nextMode === "local_only" && !current.is_local));
    if (blocked) {
      activeProviderId = "offline";
      addLog("info", `Switched active provider to Offline Local Engine for ${nextMode} policy.`);
    }
    void refreshValidationAndEstimate();
  }

  async function handlePreview5() {
    if (!schema) return;
    try {
      output = await api.previewRows(schema, 5, seed);
      workspace = "grid";
      addLog("ok", `Previewed 5 rows in ${output.elapsed_ms}ms`);
    } catch (e) {
      addLog("err", `Preview failed: ${String(e)}`);
      showToast(`Preview failed: ${String(e)}`);
    }
  }

  async function handleRunGeneration() {
    if (!schema || !activeProvider || running) return;
    running = true;
    progress = null;
    workspace = "console";
    addLog("info", `Starting generation of ${rowCount} rows via ${activeProvider.label}...`);
    try {
      const res = await api.runGeneration(
        schema,
        rowCount,
        seed,
        activeProvider,
        executionMode
      );
      output = res;
      progress = {
        completed_rows: res.rows.length,
        total_rows: rowCount,
        rows_per_sec: res.rows_per_sec,
        elapsed_ms: res.elapsed_ms,
        status: "Completed",
      };
      addLog("ok", `Generated ${res.rows.length} rows in ${res.elapsed_ms}ms (${res.rows_per_sec} rows/s)`);
      showToast(`Generated ${res.rows.length} rows (${res.rows_per_sec} rows/s)`);
    } catch (e) {
      addLog("err", `Generation stopped: ${String(e)}`);
      showToast(String(e));
    } finally {
      running = false;
    }
  }

  async function handleCancel() {
    await api.cancelGeneration();
    addLog("info", "Cancellation signal sent.");
  }

  async function handleExport(format: ExportFormat, neutralizeCsv: boolean) {
    if (!schema || !output) return;
    const ext = format === "sqlite" ? "sqlite" : format;
    const defaultFilename = `${schema.tables[0]?.name ?? "dataset"}.${ext}`;
    try {
      const target = await api.pickExportPath(defaultFilename, format);
      if (!target) {
        addLog("info", "Export canceled.");
        return;
      }
      const res = await api.exportLastRun({
        directory: target.directory,
        filename: target.filename,
        format,
        tableName: schema.tables[0]?.name ?? "records",
        neutralizeCsvFormulas: neutralizeCsv,
        providerId: activeProviderId,
        projectName: schema.metadata.name,
      });
      addLog("ok", `Exported ${res.rows} rows (${res.bytes} bytes) -> ${res.path}`);
      showToast(`Exported ${target.filename} (${res.bytes} B)`);
      runs = await api.listRuns();
    } catch (e) {
      addLog("err", `Export failed: ${String(e)}`);
      showToast(`Export failed: ${String(e)}`);
    }
  }

  async function handleScanLocal() {
    localRuntimes = await api.scanLocalRuntimes(executionMode);
    addLog("info", "Scanned local inference endpoints (Ollama / LM Studio).");
  }

  async function handleSaveKey(providerId: string, apiKey: string) {
    try {
      await api.setProviderKey(providerId, apiKey);
      keyStatus[providerId] = await api.checkProviderKey(providerId);
      showToast(
        apiKey.trim()
          ? `Saved OS keychain entry for ${providerId}`
          : `Cleared OS keychain entry for ${providerId}`
      );
    } catch (e) {
      showToast(`Keychain error: ${String(e)}`);
    }
  }

  async function handleSaveProject() {
    if (!schema) return;
    const id =
      schema.metadata.name
        .toLowerCase()
        .replace(/[^a-z0-9]+/g, "_")
        .replace(/^_+|_+$/g, "") || "untitled_project";
    try {
      await api.saveProject(id, schema);
      projects = await api.listProjects();
      showToast(`Saved project '${schema.metadata.name}'`);
    } catch (e) {
      showToast(`Save failed: ${String(e)}`);
    }
  }

  async function handleLoadProject(id: string) {
    try {
      schema = await api.loadProject(id);
      rowCount = schema.defaults.row_count;
      seed = schema.defaults.seed;
      workspace = "schema";
      await refreshValidationAndEstimate();
      showToast(`Loaded '${schema.metadata.name}'`);
    } catch (e) {
      showToast(`Load failed: ${String(e)}`);
    }
  }

  async function handleDeleteProject(id: string) {
    try {
      await api.deleteProject(id);
      projects = await api.listProjects();
      showToast("Project deleted");
    } catch (e) {
      showToast(`Delete failed: ${String(e)}`);
    }
  }

  async function handleRefreshYaml() {
    if (!schema) return;
    yamlText = await api.exportSchemaYaml(schema);
  }

  async function handleImportYaml(raw: string) {
    try {
      schema = await api.importSchemaYaml(raw);
      rowCount = schema.defaults.row_count;
      seed = schema.defaults.seed;
      await refreshValidationAndEstimate();
      workspace = "schema";
      showToast("Applied YAML schema to studio");
    } catch (e) {
      showToast(`Invalid YAML: ${String(e)}`);
    }
  }

  onMount(() => {
    let unlisten: (() => void) | null = null;
    let disposed = false;

    (async () => {
      try {
        const saved = localStorage.getItem("zylthra-theme") as ThemeName | null;
        if (saved && THEMES.includes(saved)) {
          theme = saved;
        }
      } catch {
        // ignore
      }
      document.documentElement.setAttribute("data-theme", theme);

      unlisten = await api.listenProgress((ev) => {
        if (!disposed) {
          progress = ev;
        }
      });

      templates = await api.getStarterTemplates();
      providers = await api.getProviders();
      if (templates.length > 0) {
        const initial: DatasetSchema = JSON.parse(JSON.stringify(templates[0]));
        schema = initial;
        rowCount = initial.defaults.row_count;
        seed = initial.defaults.seed;
      }
      localRuntimes = await api.scanLocalRuntimes(executionMode);
      projects = await api.listProjects();
      runs = await api.listRuns();

      for (const p of providers) {
        if (!p.is_local) {
          keyStatus[p.id] = await api.checkProviderKey(p.id);
        }
      }
      await refreshValidationAndEstimate();
    })();

    return () => {
      disposed = true;
      if (unlisten) unlisten();
      if (toastTimer) clearTimeout(toastTimer);
    };
  });
</script>

<div class="app-shell">
  <!-- 42px Top Command Bar -->
  <header class="top-bar">
    <div class="bar-left">
      <div class="brand-mark">
        <Icon name="brand" size={20} strokeWidth={1.85} />
        <h1 class="brand-name">Zylthra</h1>
      </div>
      <span class="sep" aria-hidden="true">/</span>
      <span class="breadcrumb">{schema?.metadata.name ?? "Untitled Schema"}</span>
    </div>

    <div class="bar-right">
      <button
        type="button"
        class="provider-pill"
        onclick={() => (workspace = "providers")}
        title="Configure generation provider & privacy mode"
      >
        <span class="pill-dot" class:local={activeProvider?.is_local} aria-hidden="true"></span>
        <span class="mono">{activeProvider?.label ?? "Offline"}</span>
      </button>

      {#if estimate}
        <span class="estimate-chip mono">
          {estimate.row_count.toLocaleString()} rows ·
          {#if estimate.llm_columns > 0}
            ~{((estimate.estimated_input_tokens + estimate.estimated_output_tokens) / 1000).toFixed(1)}k tok · ${estimate.estimated_cost_usd.toFixed(3)}
          {:else}
            $0.00 · ~{estimate.estimated_seconds}s
          {/if}
        </span>
      {/if}

      <button type="button" onclick={handlePreview5} disabled={!schema || !!validationError}>
        <Icon name="preview" size={14} />
        Preview 5 Rows
      </button>
      <button
        type="button"
        class="primary"
        onclick={handleRunGeneration}
        disabled={!schema || !!validationError || running}
      >
        <Icon name="play" size={14} />
        {running ? "Running..." : "Generate"}
      </button>
    </div>
  </header>

  <!-- Center Studio Body: Left Icon Rail + Active Workspace -->
  <div class="shell-body">
    <nav class="rail" aria-label="Primary workspaces">
      <div class="rail-group">
        <button
          type="button"
          class="rail-btn"
          class:active={workspace === "schema"}
          aria-current={workspace === "schema" ? "page" : undefined}
          title="Schema Studio"
          aria-label="Schema Studio"
          onclick={() => (workspace = "schema")}
        >
          <Icon name="schema" size={18} />
        </button>
        <button
          type="button"
          class="rail-btn"
          class:active={workspace === "grid"}
          aria-current={workspace === "grid" ? "page" : undefined}
          title="Data Grid & Quality Profiler"
          aria-label="Data Grid"
          onclick={() => (workspace = "grid")}
        >
          <Icon name="grid" size={18} />
        </button>
        <button
          type="button"
          class="rail-btn"
          class:active={workspace === "console"}
          aria-current={workspace === "console" ? "page" : undefined}
          title="Generation Console"
          aria-label="Generation Console"
          onclick={() => (workspace = "console")}
        >
          <Icon name="console" size={18} />
        </button>
        <button
          type="button"
          class="rail-btn"
          class:active={workspace === "providers"}
          aria-current={workspace === "providers" ? "page" : undefined}
          title="Provider Hub & Privacy Policy"
          aria-label="Provider Hub"
          onclick={() => (workspace = "providers")}
        >
          <Icon name="providers" size={18} />
        </button>
        <button
          type="button"
          class="rail-btn"
          class:active={workspace === "library"}
          aria-current={workspace === "library" ? "page" : undefined}
          title="Project Library & YAML Recipes"
          aria-label="Project Library"
          onclick={() => (workspace = "library")}
        >
          <Icon name="library" size={18} />
        </button>
      </div>

      <div class="rail-group">
        <button
          type="button"
          class="rail-btn"
          title={`Switch theme (current: ${theme})`}
          aria-label={`Switch theme (${theme})`}
          onclick={cycleTheme}
        >
          <Icon name="theme" size={18} />
        </button>
      </div>
    </nav>

    <main class="workspace-stage">
      {#if workspace === "schema" && schema}
        <SchemaStudio
          bind:schema
          {templates}
          bind:rowCount
          bind:seed
          {validationError}
          onSelectTemplate={(tmpl) => {
            schema = JSON.parse(JSON.stringify(tmpl));
            rowCount = tmpl.defaults.row_count;
            seed = tmpl.defaults.seed;
            refreshValidationAndEstimate();
          }}
          onSchemaChange={refreshValidationAndEstimate}
        />
      {:else if workspace === "grid"}
        <DataGrid {output} onPreview5={handlePreview5} onExport={handleExport} />
      {:else if workspace === "console"}
        <GenerationConsole
          {running}
          {progress}
          {estimate}
          {output}
          {logs}
          onRun={handleRunGeneration}
          onCancel={handleCancel}
        />
      {:else if workspace === "providers"}
        <ProviderHub
          bind:providers
          bind:activeProviderId
          {executionMode}
          {localRuntimes}
          {keyStatus}
          onModeChange={handleExecutionModeChange}
          onProviderSelect={refreshValidationAndEstimate}
          onScanLocal={handleScanLocal}
          onSaveKey={handleSaveKey}
        />
      {:else if workspace === "library"}
        <ProjectLibrary
          {projects}
          {runs}
          bind:yamlText
          onSaveCurrent={handleSaveProject}
          onLoadProject={handleLoadProject}
          onDeleteProject={handleDeleteProject}
          onRefreshYaml={handleRefreshYaml}
          onImportYaml={handleImportYaml}
        />
      {/if}
    </main>
  </div>

  <!-- 24px Bottom Status Bar -->
  <footer class="status-bar mono">
    <div class="status-left">
      <span class="status-item">MODE: {executionMode.replace("_", " ").toUpperCase()}</span>
      <span class="status-item" class:ok={!validationError} class:err={!!validationError}>
        {validationError ? "SCHEMA INVALID" : "SCHEMA VALID"}
      </span>
    </div>
    <div class="status-right">
      <span class="status-item">THEME: {theme.toUpperCase()}</span>
      <span class="status-item">v3.0.0</span>
    </div>
  </footer>

  <div role="status" aria-live="polite" aria-atomic="true">
    {#if toast}
      <div class="toast">{toast}</div>
    {/if}
  </div>
</div>

<style>
  .app-shell {
    display: grid;
    grid-template-rows: 42px minmax(0, 1fr) 24px;
    width: 100%;
    height: 100%;
    position: relative;
  }

  .top-bar {
    background: var(--bg-canvas);
    border-bottom: 1px solid var(--border-hairline);
    padding: 0 12px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .bar-left,
  .bar-right {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .brand-mark {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    color: var(--accent-text);
    font-weight: 600;
    letter-spacing: -0.01em;
  }

  .brand-name {
    margin: 0;
    color: var(--text-primary);
    font-size: 13.5px;
    font-weight: 600;
  }

  .sep {
    color: var(--border-strong);
  }

  .breadcrumb {
    color: var(--text-secondary);
    font-size: 12.5px;
  }

  .provider-pill {
    padding: 4px 9px;
    font-size: 12px;
    white-space: nowrap;
  }

  .pill-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--accent-text);
  }

  .pill-dot.local {
    background: var(--status-ok);
  }

  .estimate-chip {
    font-size: 11.5px;
    color: var(--text-muted);
    padding: 0 6px;
    white-space: nowrap;
  }

  .shell-body {
    display: grid;
    grid-template-columns: 50px minmax(0, 1fr);
    min-height: 0;
  }

  .rail {
    background: var(--bg-canvas);
    border-right: 1px solid var(--border-hairline);
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    align-items: center;
    padding: 8px 0;
  }

  .rail-group {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .rail-btn {
    width: 36px;
    height: 36px;
    padding: 0;
    justify-content: center;
    background: transparent;
    border: 1px solid transparent;
    color: var(--text-muted);
  }

  .rail-btn:hover {
    color: var(--text-primary);
    background: var(--bg-elevated);
  }

  .rail-btn.active {
    color: var(--accent-text);
    background: var(--accent-subtle);
    border-color: var(--accent);
  }

  .workspace-stage {
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }

  .status-bar {
    background: var(--bg-canvas);
    border-top: 1px solid var(--border-hairline);
    padding: 0 12px;
    font-size: 11px;
    color: var(--text-muted);
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .status-left,
  .status-right {
    display: flex;
    gap: 14px;
  }

  .status-item.ok {
    color: var(--status-ok);
  }

  .status-item.err {
    color: var(--status-err);
  }

  .toast {
    position: absolute;
    right: 16px;
    bottom: 34px;
    background: var(--bg-elevated);
    border: 1px solid var(--border-strong);
    color: var(--text-primary);
    padding: 7px 12px;
    border-radius: 5px;
    font-size: 12px;
    z-index: 50;
  }
</style>
