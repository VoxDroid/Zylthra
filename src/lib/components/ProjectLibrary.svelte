<script lang="ts">
  import Icon from "./Icon.svelte";
  import type { RunHistoryRecord, SavedProjectSummary } from "../types";

  let {
    projects,
    runs,
    yamlText = $bindable(),
    onSaveCurrent,
    onLoadProject,
    onDeleteProject,
    onRefreshYaml,
    onImportYaml,
  }: {
    projects: SavedProjectSummary[];
    runs: RunHistoryRecord[];
    yamlText: string;
    onSaveCurrent: () => void;
    onLoadProject: (id: string) => void;
    onDeleteProject: (id: string) => void;
    onRefreshYaml: () => void;
    onImportYaml: (yaml: string) => void;
  } = $props();

  const TAB_ORDER: Array<"projects" | "runs" | "yaml"> = ["projects", "runs", "yaml"];
  let tab = $state<"projects" | "runs" | "yaml">("projects");

  function selectTab(next: "projects" | "runs" | "yaml") {
    tab = next;
    if (next === "yaml") onRefreshYaml();
  }

  function handleTabKeydown(e: KeyboardEvent, idx: number) {
    let nextIdx: number | null = null;
    if (e.key === "ArrowRight") nextIdx = (idx + 1) % TAB_ORDER.length;
    else if (e.key === "ArrowLeft") nextIdx = (idx - 1 + TAB_ORDER.length) % TAB_ORDER.length;
    else if (e.key === "Home") nextIdx = 0;
    else if (e.key === "End") nextIdx = TAB_ORDER.length - 1;
    if (nextIdx !== null) {
      e.preventDefault();
      const nextTab = TAB_ORDER[nextIdx];
      selectTab(nextTab);
      const list = (e.currentTarget as HTMLElement).parentElement;
      const btn = list?.querySelectorAll<HTMLButtonElement>('[role="tab"]')[nextIdx];
      btn?.focus();
    }
  }
</script>

<div class="lib-wrap">
  <div class="lib-toolbar">
    <div class="tabs" role="tablist" aria-label="Library sections">
      <button
        type="button"
        role="tab"
        id="tab-projects"
        tabindex={tab === "projects" ? 0 : -1}
        aria-selected={tab === "projects"}
        aria-controls="panel-projects"
        class:active={tab === "projects"}
        onclick={() => selectTab("projects")}
        onkeydown={(e) => handleTabKeydown(e, 0)}
      >
        Saved Projects ({projects.length})
      </button>
      <button
        type="button"
        role="tab"
        id="tab-runs"
        tabindex={tab === "runs" ? 0 : -1}
        aria-selected={tab === "runs"}
        aria-controls="panel-runs"
        class:active={tab === "runs"}
        onclick={() => selectTab("runs")}
        onkeydown={(e) => handleTabKeydown(e, 1)}
      >
        Run History ({runs.length})
      </button>
      <button
        type="button"
        role="tab"
        id="tab-yaml"
        tabindex={tab === "yaml" ? 0 : -1}
        aria-selected={tab === "yaml"}
        aria-controls="panel-yaml"
        class:active={tab === "yaml"}
        onclick={() => selectTab("yaml")}
        onkeydown={(e) => handleTabKeydown(e, 2)}
      >
        Portable YAML Recipe
      </button>
    </div>

    <button type="button" class="primary" onclick={onSaveCurrent}>
      <Icon name="check" size={14} />
      Save Active Project
    </button>
  </div>

  <div class="lib-body">
    {#if tab === "projects"}
      <div id="panel-projects" role="tabpanel" aria-labelledby="tab-projects">
        {#if projects.length === 0}
          <div class="empty">
            <p>No saved projects yet. Click <strong>Save Active Project</strong> to persist your current schema cleanly (without secrets).</p>
          </div>
        {:else}
          <table class="lib-table">
            <thead>
              <tr>
                <th scope="col">Project Name</th>
                <th scope="col">Description</th>
                <th scope="col">Columns</th>
                <th scope="col">Updated</th>
                <th scope="col" class="act-col">Actions</th>
              </tr>
            </thead>
            <tbody>
              {#each projects as p}
                <tr>
                  <td class="strong">{p.name}</td>
                  <td class="muted">{p.description}</td>
                  <td class="mono">{p.column_count}</td>
                  <td class="mono muted">{p.updated_at.slice(0, 19).replace("T", " ")}</td>
                  <td class="act-col">
                    <button type="button" aria-label={`Open ${p.name}`} onclick={() => onLoadProject(p.id)}>Open</button>
                    <button type="button" class="danger" aria-label={`Delete ${p.name}`} onclick={() => onDeleteProject(p.id)}>Delete</button>
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        {/if}
      </div>
    {:else if tab === "runs"}
      <div id="panel-runs" role="tabpanel" aria-labelledby="tab-runs">
        {#if runs.length === 0}
          <div class="empty">
            <p>No exported runs recorded yet. Export a dataset from the Data Grid to log it here.</p>
          </div>
        {:else}
          <table class="lib-table">
            <thead>
              <tr>
                <th scope="col">Project</th>
                <th scope="col">Provider</th>
                <th scope="col">Rows</th>
                <th scope="col">Format</th>
                <th scope="col">Duration</th>
                <th scope="col">Output Path</th>
              </tr>
            </thead>
            <tbody>
              {#each runs as r}
                <tr>
                  <td class="strong">{r.project_name}</td>
                  <td class="mono">{r.provider_id}</td>
                  <td class="mono">{r.row_count}</td>
                  <td class="mono">{r.format.toUpperCase()}</td>
                  <td class="mono">{r.elapsed_ms}ms</td>
                  <td class="mono muted">{r.output_path}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        {/if}
      </div>
    {:else}
      <div id="panel-yaml" role="tabpanel" aria-labelledby="tab-yaml" class="yaml-pane">
        <div class="yaml-actions">
          <span class="muted">Zero-secret portable schema recipe (`.zylthra.yaml`) for Git & CLI automation.</span>
          <div class="yaml-btns">
            <button type="button" onclick={onRefreshYaml}>Refresh from Studio</button>
            <button type="button" class="primary" onclick={() => onImportYaml(yamlText)}>
              <Icon name="import" size={14} />
              Apply YAML to Studio
            </button>
          </div>
        </div>
        <textarea
          class="yaml-editor mono"
          aria-label="Portable YAML schema recipe"
          bind:value={yamlText}
          spellcheck="false"
        ></textarea>
      </div>
    {/if}
  </div>
</div>

<style>
  .lib-wrap {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--bg-surface);
  }

  .lib-toolbar {
    height: 44px;
    padding: 0 14px;
    border-bottom: 1px solid var(--border-hairline);
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .tabs {
    display: flex;
    gap: 6px;
  }

  .tabs button.active {
    background: var(--accent-subtle);
    border-color: var(--accent);
    color: var(--accent-text);
  }

  .lib-body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 14px;
  }

  .empty {
    color: var(--text-muted);
    padding: 24px;
    border: 1px dashed var(--border-hairline);
    border-radius: 6px;
  }

  .lib-table {
    width: 100%;
    border-collapse: collapse;
  }

  .lib-table th {
    text-align: left;
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--text-muted);
    padding: 8px 10px;
    border-bottom: 1px solid var(--border-hairline);
  }

  .lib-table td {
    padding: 8px 10px;
    border-bottom: 1px solid var(--border-hairline);
  }

  .strong {
    font-weight: 500;
  }

  .muted {
    color: var(--text-muted);
    font-size: 12px;
  }

  th.act-col,
  .act-col {
    text-align: right;
    white-space: nowrap;
  }

  .yaml-pane {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .yaml-actions {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .yaml-btns {
    display: flex;
    gap: 8px;
  }

  .yaml-editor {
    flex: 1;
    min-height: 340px;
    resize: none;
    line-height: 1.5;
    padding: 12px;
  }
</style>
