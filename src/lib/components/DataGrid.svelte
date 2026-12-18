<script lang="ts">
  import Icon from "./Icon.svelte";
  import type { ExportFormat, GenerationOutput } from "../types";

  let {
    output,
    onPreview5,
    onExport,
  }: {
    output: GenerationOutput | null;
    onPreview5: () => void;
    onExport: (format: ExportFormat, neutralizeCsv: boolean) => void;
  } = $props();

  let searchQuery = $state("");
  let sortCol = $state<number | null>(null);
  let sortAsc = $state(true);
  let showQuality = $state(false);
  let exportFormat = $state<ExportFormat>("csv");
  let neutralizeCsv = $state(true);

  let filteredRows = $derived.by(() => {
    if (!output) return [];
    const q = searchQuery.trim().toLowerCase();
    let list = q
      ? output.rows.filter((r) =>
          r.some(([, v]) => String(v ?? "").toLowerCase().includes(q))
        )
      : [...output.rows];

    if (sortCol !== null) {
      const idx = sortCol;
      list.sort((a, b) => {
        const av = String(a[idx]?.[1] ?? "");
        const bv = String(b[idx]?.[1] ?? "");
        const an = Number(av);
        const bn = Number(bv);
        if (!Number.isNaN(an) && !Number.isNaN(bn) && av !== "" && bv !== "") {
          return sortAsc ? an - bn : bn - an;
        }
        return sortAsc ? av.localeCompare(bv) : bv.localeCompare(av);
      });
    }
    return list.slice(0, 500);
  });

  function toggleSort(idx: number) {
    if (sortCol === idx) {
      sortAsc = !sortAsc;
    } else {
      sortCol = idx;
      sortAsc = true;
    }
  }
</script>

<div class="grid-workspace">
  <div class="grid-toolbar">
    <div class="tool-left">
      <input
        type="text"
        class="search-input"
        placeholder="Filter rows..."
        aria-label="Filter rows"
        bind:value={searchQuery}
      />
      <button type="button" onclick={onPreview5}>
        <Icon name="preview" size={14} />
        Refresh 5-Row Sample
      </button>
      <button
        type="button"
        class:active-toggle={showQuality}
        aria-pressed={showQuality}
        onclick={() => (showQuality = !showQuality)}
        disabled={!output}
      >
        <Icon name="quality" size={14} />
        Quality Profile
      </button>
    </div>

    <div class="tool-right">
      <label class="neutralize-opt" title="Prefix =, +, -, @ cells with apostrophe to block spreadsheet formula execution">
        <input type="checkbox" bind:checked={neutralizeCsv} />
        Safe CSV
      </label>
      <select class="fmt-select mono" bind:value={exportFormat} aria-label="Export format">
        <option value="csv">CSV</option>
        <option value="jsonl">JSONL</option>
        <option value="json">JSON</option>
        <option value="sql">SQL INSERT</option>
        <option value="sqlite">SQLite DB</option>
      </select>
      <button
        type="button"
        class="primary"
        disabled={!output}
        onclick={() => onExport(exportFormat, neutralizeCsv)}
      >
        <Icon name="export" size={14} />
        Export
      </button>
    </div>
  </div>

  {#if !output}
    <div class="empty-state">
      <Icon name="grid" size={28} />
      <p>No preview or dataset generated yet.</p>
      <button type="button" class="primary" onclick={onPreview5}>
        <Icon name="preview" size={14} />
        Run 5-Row Dry-Run Preview
      </button>
    </div>
  {:else}
    <div class="grid-body" class:with-quality={showQuality}>
      <div class="table-scroll">
        <table class="data-table">
          <thead>
            <tr>
              <th scope="col" class="idx-col">#</th>
              {#each output.columns as col, i}
                <th
                  scope="col"
                  aria-sort={sortCol === i ? (sortAsc ? "ascending" : "descending") : "none"}
                >
                  <button type="button" class="th-btn" onclick={() => toggleSort(i)}>
                    <span class="mono">{col}</span>
                    {#if sortCol === i}
                      <span class="sort-ind" aria-hidden="true">{sortAsc ? "↑" : "↓"}</span>
                    {/if}
                  </button>
                </th>
              {/each}
            </tr>
          </thead>
          <tbody>
            {#each filteredRows as row, rIdx}
              <tr>
                <td class="idx-col mono">{rIdx + 1}</td>
                {#each row as [, val]}
                  <td class="mono cell" class:is-null={val === null}>
                    {val === null ? "NULL" : String(val)}
                  </td>
                {/each}
              </tr>
            {/each}
          </tbody>
        </table>
      </div>

      {#if showQuality}
        <aside class="quality-drawer" aria-label="Quality Profiler">
          <div class="q-head">
            <h2 class="section-label">Quality Profiler</h2>
            <span class="mono q-meta">
              {output.quality.total_rows} rows · {output.quality.duplicate_rows} dupes
            </span>
          </div>
          <div class="q-list">
            {#each output.quality.columns as cq}
              <div class="q-card">
                <div class="q-card-top">
                  <span class="mono q-col-name">{cq.name}</span>
                  <span class="mono q-stat">
                    {cq.distinct_count} unique ({cq.uniqueness_pct}%) · {cq.null_rate_pct}% null
                  </span>
                </div>
                {#if cq.numeric}
                  {@const peak = Math.max(1, ...cq.numeric.histogram)}
                  <div class="q-num mono">
                    min {cq.numeric.min} · p50 {cq.numeric.p50} · p95 {cq.numeric.p95} · max {cq.numeric.max}
                  </div>
                  <svg
                    class="hist-svg"
                    viewBox="0 0 100 28"
                    preserveAspectRatio="none"
                    role="img"
                    aria-label={`Histogram for ${cq.name}`}
                  >
                    {#each cq.numeric.histogram as count, bIdx}
                      {@const barH = Math.max(2.5, (count / peak) * 26)}
                      <rect
                        class="hist-rect"
                        x={bIdx * 10 + 1}
                        y={28 - barH}
                        width="8"
                        height={barH}
                        rx="1.5"
                      />
                    {/each}
                  </svg>
                {:else if cq.top_values.length > 0}
                  <div class="top-vals">
                    {#each cq.top_values.slice(0, 3) as tv}
                      <div class="tv-row mono">
                        <span class="tv-label">{tv.value}</span>
                        <span class="tv-pct">{tv.share_pct}%</span>
                      </div>
                    {/each}
                  </div>
                {/if}
              </div>
            {/each}
          </div>
        </aside>
      {/if}
    </div>
  {/if}
</div>

<style>
  .grid-workspace {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    background: var(--bg-surface);
  }

  .grid-toolbar {
    height: 44px;
    padding: 0 14px;
    border-bottom: 1px solid var(--border-hairline);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-shrink: 0;
  }

  .tool-left,
  .tool-right {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .search-input {
    width: 210px;
  }

  .fmt-select {
    width: 112px;
  }

  .neutralize-opt {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 12px;
    color: var(--text-secondary);
    cursor: pointer;
  }

  .active-toggle {
    background: var(--accent-subtle);
    border-color: var(--accent);
    color: var(--accent-text);
  }

  .empty-state {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    color: var(--text-muted);
  }

  .grid-body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 1fr;
  }

  .grid-body.with-quality {
    grid-template-columns: minmax(0, 1fr) 330px;
  }

  .table-scroll {
    overflow: auto;
    min-height: 0;
  }

  .data-table {
    width: 100%;
    border-collapse: collapse;
  }

  .data-table th {
    position: sticky;
    top: 0;
    background: var(--bg-elevated);
    border-bottom: 1px solid var(--border-hairline);
    border-right: 1px solid var(--border-hairline);
    padding: 0;
    text-align: left;
    font-size: 11.5px;
    color: var(--text-secondary);
    white-space: nowrap;
  }

  .th-btn {
    width: 100%;
    border: none;
    border-radius: 0;
    background: transparent;
    padding: 6px 10px;
    justify-content: space-between;
    color: var(--text-secondary);
    font-size: 11.5px;
    font-weight: 600;
  }

  .th-btn:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }

  .data-table td {
    padding: 5px 10px;
    border-bottom: 1px solid var(--border-hairline);
    border-right: 1px solid var(--border-hairline);
    font-size: 12px;
    max-width: 280px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .idx-col {
    width: 48px;
    padding: 6px 10px;
    color: var(--text-muted);
    text-align: right;
    background: var(--bg-canvas);
  }

  .cell.is-null {
    color: var(--text-muted);
    font-style: italic;
  }

  .quality-drawer {
    border-left: 1px solid var(--border-hairline);
    background: var(--bg-canvas);
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .q-head {
    padding: 10px 12px;
    border-bottom: 1px solid var(--border-hairline);
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .q-head h2 {
    margin: 0;
  }

  .q-meta {
    font-size: 11px;
    color: var(--text-muted);
  }

  .q-list {
    padding: 10px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .q-card {
    background: var(--bg-surface);
    border: 1px solid var(--border-hairline);
    border-radius: 5px;
    padding: 8px 10px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .q-card-top {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 6px;
  }

  .q-col-name {
    font-weight: 600;
    font-size: 12px;
  }

  .q-stat,
  .q-num {
    font-size: 11px;
    color: var(--text-muted);
  }

  .hist-svg {
    width: 100%;
    height: 28px;
    display: block;
  }

  .hist-rect {
    fill: var(--accent-text);
  }

  .top-vals {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .tv-row {
    display: flex;
    justify-content: space-between;
    font-size: 11px;
    color: var(--text-secondary);
  }

  .tv-label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 210px;
  }

  .tv-pct {
    color: var(--text-muted);
  }
</style>
