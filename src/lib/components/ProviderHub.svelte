<script lang="ts">
  import Icon from "./Icon.svelte";
  import type { ExecutionMode, LocalRuntimeStatus, ProviderConfig } from "../types";

  let {
    providers = $bindable(),
    activeProviderId = $bindable(),
    executionMode,
    localRuntimes,
    keyStatus,
    onModeChange,
    onProviderSelect,
    onScanLocal,
    onSaveKey,
  }: {
    providers: ProviderConfig[];
    activeProviderId: string;
    executionMode: ExecutionMode;
    localRuntimes: LocalRuntimeStatus[];
    keyStatus: Record<string, boolean>;
    onModeChange: (mode: ExecutionMode) => void;
    onProviderSelect: () => void;
    onScanLocal: () => void;
    onSaveKey: (providerId: string, apiKey: string) => void;
  } = $props();

  let draftKeys = $state<Record<string, string>>({});
</script>

<div class="hub-wrap">
  <div class="mode-bar">
    <div class="mode-copy">
      <h2 class="mode-title">
        <Icon name="offline" size={16} />
        <span>Network & Privacy Policy</span>
      </h2>
      <p class="mode-sub">
        API keys are stored exclusively in your OS Keychain / Credential Manager—never inside SQLite or portable schemas.
      </p>
    </div>
    <div class="segmented" role="group" aria-label="Execution mode">
      <button
        type="button"
        class:active={executionMode === "air_gapped"}
        aria-pressed={executionMode === "air_gapped"}
        onclick={() => onModeChange("air_gapped")}
      >
        Air-Gapped
      </button>
      <button
        type="button"
        class:active={executionMode === "local_only"}
        aria-pressed={executionMode === "local_only"}
        onclick={() => onModeChange("local_only")}
      >
        Local-Only
      </button>
      <button
        type="button"
        class:active={executionMode === "cloud_enabled"}
        aria-pressed={executionMode === "cloud_enabled"}
        onclick={() => onModeChange("cloud_enabled")}
      >
        Cloud HTTPS
      </button>
    </div>
  </div>

  <div class="hub-body">
    <section class="hub-section">
      <div class="sec-head">
        <h3 class="section-label">Local Inference Runtimes (Loopback)</h3>
        <button type="button" onclick={onScanLocal} disabled={executionMode === "air_gapped"}>
          Scan Localhost
        </button>
      </div>
      <div class="runtime-grid">
        {#each localRuntimes as rt}
          <div class="runtime-row">
            <div class="rt-left">
              <span class="dot" class:online={rt.online} aria-hidden="true"></span>
              <div>
                <div class="rt-name">{rt.label}</div>
                <div class="rt-url mono">{rt.base_url}</div>
              </div>
            </div>
            <div class="rt-right mono">
              {#if rt.online}
                <span class="ok-text">{rt.latency_ms}ms · {rt.models.length} models</span>
              {:else}
                <span class="muted-text">Offline</span>
              {/if}
            </div>
          </div>
        {/each}
      </div>
    </section>

    <section class="hub-section">
      <div class="sec-head">
        <h3 class="section-label">Active Generation Provider</h3>
      </div>

      <div class="provider-table-wrap">
        <table class="prov-table">
          <thead>
            <tr>
              <th scope="col">Provider</th>
              <th scope="col">Model</th>
              <th scope="col">Endpoint</th>
              <th scope="col">OS Keychain</th>
              <th scope="col" class="act-col">Select</th>
            </tr>
          </thead>
          <tbody>
            {#each providers as prov}
              {@const blocked =
                (executionMode === "air_gapped" && prov.kind !== "offline_only") ||
                (executionMode === "local_only" && !prov.is_local)}
              <tr class:active-row={prov.id === activeProviderId} class:blocked>
                <td>
                  <div class="prov-name">{prov.label}</div>
                  <div class="prov-cost mono">
                    {prov.is_local ? "$0 / local" : `$${prov.input_cost_per_1m} in · $${prov.output_cost_per_1m} out / 1M`}
                  </div>
                </td>
                <td>
                  <input
                    type="text"
                    class="mono model-in"
                    bind:value={prov.model}
                    disabled={prov.kind === "offline_only" || blocked}
                    aria-label={`Model for ${prov.label}`}
                  />
                </td>
                <td class="mono url-cell">{prov.base_url || "in-process"}</td>
                <td>
                  {#if prov.is_local}
                    <span class="mono muted-text">Not required</span>
                  {:else}
                    <div class="key-inline">
                      <input
                        type="password"
                        placeholder={keyStatus[prov.id] ? "•••••••• (saved in keychain)" : "Paste API key"}
                        bind:value={draftKeys[prov.id]}
                        disabled={blocked}
                        aria-label={`API key for ${prov.label}`}
                      />
                      <button
                        type="button"
                        disabled={blocked || !(draftKeys[prov.id] ?? "").trim()}
                        onclick={async () => {
                          try {
                            await onSaveKey(prov.id, draftKeys[prov.id] ?? "");
                            draftKeys[prov.id] = "";
                          } catch {
                            // Keep draft key in input so user can retry
                          }
                        }}
                      >
                        Save
                      </button>
                      {#if keyStatus[prov.id]}
                        <button
                          type="button"
                          class="danger"
                          disabled={blocked}
                          onclick={() => onSaveKey(prov.id, "")}
                        >
                          Clear
                        </button>
                      {/if}
                    </div>
                  {/if}
                </td>
                <td class="act-col">
                  <button
                    type="button"
                    class:primary={prov.id === activeProviderId}
                    disabled={blocked}
                    onclick={() => {
                      activeProviderId = prov.id;
                      onProviderSelect();
                    }}
                  >
                    {prov.id === activeProviderId ? "Active" : blocked ? "Blocked" : "Use"}
                  </button>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </section>
  </div>
</div>

<style>
  .hub-wrap {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--bg-surface);
  }

  .mode-bar {
    padding: 12px 16px;
    border-bottom: 1px solid var(--border-hairline);
    background: var(--bg-canvas);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }

  .mode-title {
    margin: 0;
    display: flex;
    align-items: center;
    gap: 7px;
    font-weight: 600;
    font-size: 13.5px;
  }

  .mode-sub {
    margin: 3px 0 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .segmented {
    display: inline-flex;
    border: 1px solid var(--border-hairline);
    border-radius: 6px;
  }

  .segmented button {
    border: none;
    border-radius: 0;
    border-right: 1px solid var(--border-hairline);
    background: var(--bg-surface);
    padding: 6px 12px;
  }

  .segmented button:first-child {
    border-radius: 5px 0 0 5px;
  }

  .segmented button:last-child {
    border-right: none;
    border-radius: 0 5px 5px 0;
  }

  .segmented button.active {
    background: var(--accent);
    color: var(--accent-fg);
  }

  .segmented button.active:focus-visible {
    outline: 2px solid var(--text-primary);
    outline-offset: 2px;
    position: relative;
    z-index: 1;
  }

  .hub-body {
    flex: 1;
    overflow-y: auto;
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .hub-section {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .sec-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .sec-head h3 {
    margin: 0;
  }

  .runtime-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }

  .runtime-row {
    border: 1px solid var(--border-hairline);
    border-radius: 5px;
    padding: 10px 12px;
    background: var(--bg-canvas);
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .rt-left {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--text-muted);
  }

  .dot.online {
    background: var(--status-ok);
  }

  .rt-name {
    font-weight: 500;
  }

  .rt-url {
    font-size: 11px;
    color: var(--text-muted);
  }

  .ok-text {
    font-size: 11.5px;
    color: var(--status-ok);
  }

  .muted-text {
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .provider-table-wrap {
    border: 1px solid var(--border-hairline);
    border-radius: 5px;
    overflow: hidden;
  }

  .prov-table {
    width: 100%;
    border-collapse: collapse;
  }

  .prov-table th {
    background: var(--bg-elevated);
    border-bottom: 1px solid var(--border-hairline);
    padding: 7px 10px;
    text-align: left;
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--text-muted);
  }

  .prov-table td {
    padding: 8px 10px;
    border-bottom: 1px solid var(--border-hairline);
    vertical-align: middle;
  }

  .prov-table tr.active-row {
    background: var(--bg-active);
  }

  .prov-table tr.blocked {
    background: var(--bg-canvas);
    color: var(--text-muted);
  }

  .prov-table tr.blocked .prov-name {
    color: var(--text-muted);
  }

  .prov-name {
    font-weight: 500;
  }

  .prov-cost {
    font-size: 11px;
    color: var(--text-muted);
  }

  .model-in {
    max-width: 190px;
  }

  .url-cell {
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .key-inline {
    display: flex;
    gap: 6px;
    max-width: 280px;
  }

  th.act-col,
  .act-col {
    text-align: right;
    width: 92px;
  }
</style>
