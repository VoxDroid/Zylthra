<script lang="ts">
  import Icon from "./Icon.svelte";
  import type { GenerationOutput, PreflightEstimate, ProgressEvent } from "../types";

  let {
    running,
    progress,
    estimate,
    output,
    logs,
    onRun,
    onCancel,
  }: {
    running: boolean;
    progress: ProgressEvent | null;
    estimate: PreflightEstimate | null;
    output: GenerationOutput | null;
    logs: { ts: string; level: "info" | "ok" | "err"; msg: string }[];
    onRun: () => void;
    onCancel: () => void;
  } = $props();

  let pct = $derived(
    progress && progress.total_rows > 0
      ? Math.min(100, Math.round((progress.completed_rows / progress.total_rows) * 100))
      : output
        ? 100
        : 0
  );
</script>

<div class="console-wrap">
  <div class="telemetry-strip">
    <div class="kpi">
      <span class="section-label">Progress</span>
      <span class="kpi-val mono">
        {progress ? `${progress.completed_rows} / ${progress.total_rows}` : output ? `${output.rows.length} rows` : "Idle"}
        ({pct}%)
      </span>
    </div>
    <div class="kpi">
      <span class="section-label">Throughput</span>
      <span class="kpi-val mono">
        {progress ? `${progress.rows_per_sec} rows/s` : output ? `${output.rows_per_sec} rows/s` : "0 rows/s"}
      </span>
    </div>
    <div class="kpi">
      <span class="section-label">Est. Tokens</span>
      <span class="kpi-val mono">
        {estimate ? `${((estimate.estimated_input_tokens + estimate.estimated_output_tokens) / 1000).toFixed(1)}k` : "0.0k"}
      </span>
    </div>
    <div class="kpi">
      <span class="section-label">Est. Cost</span>
      <span class="kpi-val mono">${estimate ? estimate.estimated_cost_usd.toFixed(4) : "0.0000"}</span>
    </div>
    <div class="kpi actions-kpi">
      {#if running}
        <button type="button" class="danger" onclick={onCancel}>
          <Icon name="stop" size={14} />
          Cancel Run
        </button>
      {:else}
        <button type="button" class="primary" onclick={onRun}>
          <Icon name="play" size={14} />
          Start Generation
        </button>
      {/if}
    </div>
  </div>

  <progress class="progress-bar" value={pct} max="100" aria-label="Generation progress"></progress>

  <div class="console-split">
    <div class="log-pane">
      <div class="pane-head">
        <h2 class="section-label">Execution Log</h2>
        <span class="mono count">{logs.length} events</span>
      </div>
      <div class="log-list mono" role="log" aria-live="polite">
        {#if logs.length === 0}
          <div class="log-empty">Ready. Run a 5-row preview or full generation to stream telemetry.</div>
        {:else}
          {#each logs as entry}
            <div class="log-line {entry.level}">
              <span class="log-ts">{entry.ts}</span>
              <span class="log-msg">{entry.msg}</span>
            </div>
          {/each}
        {/if}
      </div>
    </div>
  </div>
</div>

<style>
  .console-wrap {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--bg-surface);
  }

  .telemetry-strip {
    display: grid;
    grid-template-columns: repeat(4, 1fr) auto;
    border-bottom: 1px solid var(--border-hairline);
    background: var(--bg-canvas);
  }

  .kpi {
    padding: 12px 14px;
    border-right: 1px solid var(--border-hairline);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .actions-kpi {
    border-right: none;
    justify-content: center;
  }

  .kpi-val {
    font-size: 14px;
    font-weight: 600;
  }

  .progress-bar {
    display: block;
    width: 100%;
    height: 3px;
    border: none;
    background: var(--bg-elevated);
    appearance: none;
  }

  .progress-bar::-webkit-progress-bar {
    background: var(--bg-elevated);
  }

  .progress-bar::-webkit-progress-value {
    background: var(--accent);
    transition: width 120ms linear;
  }

  .progress-bar::-moz-progress-bar {
    background: var(--accent);
  }

  .console-split {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .log-pane {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .pane-head {
    height: 34px;
    padding: 0 14px;
    border-bottom: 1px solid var(--border-hairline);
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .pane-head h2 {
    margin: 0;
  }

  .count {
    font-size: 11px;
    color: var(--text-muted);
  }

  .log-list {
    flex: 1;
    overflow-y: auto;
    padding: 10px 14px;
    font-size: 12px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .log-empty {
    color: var(--text-muted);
  }

  .log-line {
    display: flex;
    gap: 10px;
  }

  .log-ts {
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .log-line.ok .log-msg {
    color: var(--status-ok);
  }

  .log-line.err .log-msg {
    color: var(--status-err);
  }
</style>
