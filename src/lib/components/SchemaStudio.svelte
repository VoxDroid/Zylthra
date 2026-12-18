<script lang="ts">
  import Icon from "./Icon.svelte";
  import type {
    ColumnDtype,
    ColumnSpec,
    DatasetSchema,
    GeneratorSpec,
    SemanticField,
  } from "../types";

  let {
    schema = $bindable(),
    templates,
    rowCount = $bindable(),
    seed = $bindable(),
    validationError,
    onSelectTemplate,
    onSchemaChange,
  }: {
    schema: DatasetSchema;
    templates: DatasetSchema[];
    rowCount: number;
    seed: number;
    validationError: string | null;
    onSelectTemplate: (tmpl: DatasetSchema) => void;
    onSchemaChange: () => void;
  } = $props();

  let selectedIdx = $state(0);

  let table = $derived(schema.tables[0]);
  let columns = $derived(table?.columns ?? []);
  let activeCol = $derived(columns[selectedIdx] ?? columns[0] ?? null);

  const DTYPES: ColumnDtype[] = [
    "string",
    "integer",
    "float",
    "boolean",
    "category",
    "date",
    "datetime",
  ];

  const SEMANTIC_FIELDS: { value: SemanticField; label: string }[] = [
    { value: "full_name", label: "Full Name" },
    { value: "first_name", label: "First Name" },
    { value: "last_name", label: "Last Name" },
    { value: "email", label: "Email" },
    { value: "phone", label: "Phone" },
    { value: "company", label: "Company" },
    { value: "job_title", label: "Job Title" },
    { value: "country", label: "Country" },
    { value: "city", label: "City" },
    { value: "street_address", label: "Street Address" },
    { value: "ipv4", label: "IPv4 (TEST-NET)" },
    { value: "url", label: "URL" },
    { value: "currency_code", label: "Currency Code" },
    { value: "iban", label: "Synthetic IBAN" },
    { value: "sku", label: "Product SKU" },
  ];

  function addColumn() {
    const idx = columns.length + 1;
    const newCol: ColumnSpec = {
      name: `column_${idx}`,
      dtype: "string",
      nullable: false,
      null_rate: 0,
      unique: false,
      description: "",
      depends_on: [],
      constraints: {},
      generator: { kind: "semantic", field: "full_name" },
    };
    schema.tables[0].columns = [...columns, newCol];
    selectedIdx = schema.tables[0].columns.length - 1;
    onSchemaChange();
  }

  function duplicateColumn(i: number) {
    const src = JSON.parse(JSON.stringify(columns[i]));
    src.name = `${src.name}_copy`;
    const next = [...columns];
    next.splice(i + 1, 0, src);
    schema.tables[0].columns = next;
    selectedIdx = i + 1;
    onSchemaChange();
  }

  function removeColumn(i: number) {
    if (columns.length <= 1) return;
    schema.tables[0].columns = columns.filter((_, idx) => idx !== i);
    selectedIdx = Math.min(selectedIdx, schema.tables[0].columns.length - 1);
    onSchemaChange();
  }

  function changeGeneratorKind(kind: GeneratorSpec["kind"]) {
    if (!activeCol) return;
    let nextGen: GeneratorSpec;
    switch (kind) {
      case "sequence":
        nextGen = { kind: "sequence", start: 1, step: 1, prefix: null, pad_width: 0 };
        break;
      case "uuid":
        nextGen = { kind: "uuid" };
        break;
      case "semantic":
        nextGen = { kind: "semantic", field: "full_name" };
        break;
      case "statistical":
        nextGen = {
          kind: "statistical",
          distribution: { type: "uniform", min: 0, max: 100 },
          decimals: 2,
        };
        break;
      case "pattern":
        nextGen = { kind: "pattern", regex: "[A-Z]{2}-[0-9]{4}" };
        break;
      case "computed":
        nextGen = { kind: "computed", expression: "round(10 * 2, 2)" };
        break;
      case "llm":
        nextGen = {
          kind: "llm",
          prompt: "Generate a concise realistic value for this record.",
          max_tokens: 96,
          temperature: 0.7,
        };
        break;
    }
    activeCol.generator = nextGen;
    onSchemaChange();
  }

  function shortDtype(dt: string): string {
    const map: Record<string, string> = {
      string: "str",
      integer: "int",
      float: "flt",
      boolean: "bool",
      category: "cat",
      date: "date",
      datetime: "ts",
      text: "txt",
    };
    return map[dt] ?? dt.slice(0, 4);
  }

  function engineBadgeClass(kind: GeneratorSpec["kind"]): string {
    if (kind === "llm") return "badge-llm";
    if (kind === "computed") return "badge-comp";
    return "badge-local";
  }

  function generatorSummary(gen: GeneratorSpec): string {
    switch (gen.kind) {
      case "sequence":
        return `${gen.prefix ?? ""}#${gen.start} (+${gen.step})`;
      case "uuid":
        return "Deterministic UUIDv4";
      case "semantic":
        return `semantic.${gen.field}`;
      case "statistical":
        return `dist.${gen.distribution.type}`;
      case "pattern":
        return `/${gen.regex}/`;
      case "computed":
        return `= ${gen.expression}`;
      case "llm":
        return gen.prompt;
    }
  }

  function updateChoicesText(val: string) {
    if (!activeCol || activeCol.generator.kind !== "statistical") return;
    if (activeCol.generator.distribution.type !== "weighted_choice") return;
    const choices = val
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean);
    activeCol.generator.distribution.choices = choices;
    activeCol.generator.distribution.weights = [];
    onSchemaChange();
  }
</script>

<div class="studio-grid">
  <!-- Left Pane: Starter Templates & Column Outline -->
  <aside class="pane left-pane">
    <div class="pane-head">
      <h2 class="section-label">Starter Templates</h2>
    </div>
    <div class="template-list">
      {#each templates as tmpl}
        <button
          class="template-item"
          class:active={schema.metadata.name === tmpl.metadata.name}
          onclick={() => {
            onSelectTemplate(tmpl);
            selectedIdx = 0;
          }}
        >
          <span class="tmpl-name">{tmpl.metadata.name}</span>
          <span class="tmpl-meta mono">
            {tmpl.tables[0]?.columns.length ?? 0} cols
            {#if tmpl.tables[0]?.columns.some((c) => c.generator.kind === "llm")}
              · LLM
            {:else}
              · Offline
            {/if}
          </span>
        </button>
      {/each}
    </div>

    <div class="pane-head outline-head">
      <h2 class="section-label">Columns ({columns.length})</h2>
      <button class="ghost icon-only" title="Add column" aria-label="Add column" onclick={addColumn}>
        <Icon name="plus" size={14} />
      </button>
    </div>
    <div class="outline-list">
      {#each columns as col, i}
        <button
          class="outline-item"
          class:selected={i === selectedIdx}
          onclick={() => (selectedIdx = i)}
        >
          <span class="mono col-title">{col.name}</span>
          <span class="dtype-tag mono">{shortDtype(col.dtype)}</span>
        </button>
      {/each}
    </div>
  </aside>

  <!-- Center Pane: Dataset Context + Table-Based Column Builder -->
  <section class="pane center-pane">
    <div class="context-bar">
      <div class="ctx-field grow">
        <label class="section-label" for="ds-name">Dataset Name</label>
        <input
          id="ds-name"
          type="text"
          bind:value={schema.metadata.name}
          oninput={onSchemaChange}
        />
      </div>
      <div class="ctx-field rows-field">
        <label class="section-label" for="ds-rows">Rows</label>
        <div class="row-controls">
          <input
            id="ds-rows"
            type="number"
            min="1"
            max="500000"
            class="mono"
            bind:value={rowCount}
            oninput={onSchemaChange}
          />
          <div class="quick-pills">
            {#each [10, 100, 1000, 10000] as preset}
              <button
                class="pill mono"
                class:active={rowCount === preset}
                onclick={() => {
                  rowCount = preset;
                  onSchemaChange();
                }}
              >
                {preset >= 1000 ? `${preset / 1000}k` : preset}
              </button>
            {/each}
          </div>
        </div>
      </div>
      <div class="ctx-field seed-field">
        <label class="section-label" for="ds-seed">Seed</label>
        <input
          id="ds-seed"
          type="number"
          class="mono"
          bind:value={seed}
          oninput={onSchemaChange}
        />
      </div>
    </div>

    <div class="desc-row">
      <input
        type="text"
        aria-label="Dataset domain context"
        placeholder="Dataset domain context (used to ground LLM columns)..."
        bind:value={schema.metadata.description}
        oninput={onSchemaChange}
      />
    </div>

    {#if validationError}
      <div class="validation-banner" role="alert">
        <span>Schema error: {validationError}</span>
      </div>
    {/if}

    <div class="table-wrap">
      <table class="col-table">
        <thead>
          <tr>
            <th scope="col" class="name-col">Column</th>
            <th scope="col" class="type-col">Type</th>
            <th scope="col" class="engine-col">Engine</th>
            <th scope="col" class="rule-col">Rule / Prompt</th>
            <th scope="col" class="num-col">Null %</th>
            <th scope="col" class="act-col">Actions</th>
          </tr>
        </thead>
        <tbody>
          {#each columns as col, i}
            <tr
              class:selected={i === selectedIdx}
              tabindex="0"
              aria-current={i === selectedIdx ? "true" : undefined}
              onclick={() => (selectedIdx = i)}
              onkeydown={(e) => {
                if (e.target !== e.currentTarget) return;
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  selectedIdx = i;
                } else if (e.key === "ArrowDown" && i < columns.length - 1) {
                  e.preventDefault();
                  selectedIdx = i + 1;
                  (e.currentTarget.nextElementSibling as HTMLElement | null)?.focus();
                } else if (e.key === "ArrowUp" && i > 0) {
                  e.preventDefault();
                  selectedIdx = i - 1;
                  (e.currentTarget.previousElementSibling as HTMLElement | null)?.focus();
                }
              }}
            >
              <td class="mono name-cell">{col.name}</td>
              <td><span class="dtype-chip mono">{col.dtype}</span></td>
              <td>
                <span class="engine-chip mono {engineBadgeClass(col.generator.kind)}">
                  {col.generator.kind}
                </span>
              </td>
              <td class="rule-cell mono" title={generatorSummary(col.generator)}>{generatorSummary(col.generator)}</td>
              <td class="num-col mono">{col.nullable ? `${Math.round(col.null_rate * 100)}%` : "0%"}</td>
              <td class="act-col">
                <button
                  class="ghost icon-only"
                  title="Duplicate column"
                  aria-label={`Duplicate ${col.name}`}
                  onclick={(e) => {
                    e.stopPropagation();
                    duplicateColumn(i);
                  }}
                >
                  <Icon name="copy" size={14} />
                </button>
                <button
                  class="ghost icon-only danger"
                  title="Delete column"
                  aria-label={`Delete ${col.name}`}
                  disabled={columns.length <= 1}
                  onclick={(e) => {
                    e.stopPropagation();
                    removeColumn(i);
                  }}
                >
                  <Icon name="trash" size={14} />
                </button>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>

    <div class="table-footer">
      <button onclick={addColumn}>
        <Icon name="plus" size={14} />
        Add Column
      </button>
      <span class="footer-hint">
        Select any column row to configure distributions, regex constraints, formulas, or LLM prompts.
      </span>
    </div>
  </section>

  <!-- Right Pane: Contextual Column Inspector -->
  <aside class="pane right-pane">
    <div class="pane-head">
      <h2 class="section-label">Column Inspector</h2>
      {#if activeCol}
        <span class="mono inspector-col">{activeCol.name}</span>
      {/if}
    </div>

    {#if activeCol}
      <div class="inspector-body">
        <div class="field">
          <label class="section-label" for="col-name">Name</label>
          <input
            id="col-name"
            type="text"
            class="mono"
            bind:value={activeCol.name}
            oninput={onSchemaChange}
          />
        </div>

        <div class="field-row">
          <div class="field">
            <label class="section-label" for="col-dtype">Data Type</label>
            <select id="col-dtype" bind:value={activeCol.dtype} onchange={onSchemaChange}>
              {#each DTYPES as dt}
                <option value={dt}>{dt}</option>
              {/each}
            </select>
          </div>
          <div class="field">
            <label class="section-label" for="col-kind">Generator</label>
            <select
              id="col-kind"
              value={activeCol.generator.kind}
              onchange={(e) => changeGeneratorKind(e.currentTarget.value as GeneratorSpec["kind"])}
            >
              <option value="semantic">Semantic (Offline)</option>
              <option value="statistical">Statistical (Offline)</option>
              <option value="sequence">Sequence ID</option>
              <option value="uuid">UUID v4</option>
              <option value="pattern">Regex Pattern</option>
              <option value="computed">Computed Formula</option>
              <option value="llm">AI / LLM Prompt</option>
            </select>
          </div>
        </div>

        {#if activeCol.generator.kind === "semantic"}
          <div class="field">
            <label class="section-label" for="sem-field">Semantic Pool</label>
            <select
              id="sem-field"
              bind:value={activeCol.generator.field}
              onchange={onSchemaChange}
            >
              {#each SEMANTIC_FIELDS as sf}
                <option value={sf.value}>{sf.label}</option>
              {/each}
            </select>
          </div>
        {:else if activeCol.generator.kind === "sequence"}
          <div class="field-row">
            <div class="field">
              <label class="section-label" for="seq-start">Start</label>
              <input id="seq-start" type="number" class="mono" bind:value={activeCol.generator.start} oninput={onSchemaChange} />
            </div>
            <div class="field">
              <label class="section-label" for="seq-step">Step</label>
              <input id="seq-step" type="number" class="mono" bind:value={activeCol.generator.step} oninput={onSchemaChange} />
            </div>
          </div>
          <div class="field-row">
            <div class="field">
              <label class="section-label" for="seq-prefix">Prefix</label>
              <input id="seq-prefix" type="text" class="mono" placeholder="ORD-" bind:value={activeCol.generator.prefix} oninput={onSchemaChange} />
            </div>
            <div class="field">
              <label class="section-label" for="seq-pad">Zero Pad</label>
              <input id="seq-pad" type="number" min="0" max="12" class="mono" bind:value={activeCol.generator.pad_width} oninput={onSchemaChange} />
            </div>
          </div>
        {:else if activeCol.generator.kind === "pattern"}
          <div class="field">
            <label class="section-label" for="pat-rx">Bounded Regex Pattern</label>
            <input id="pat-rx" type="text" class="mono" bind:value={activeCol.generator.regex} oninput={onSchemaChange} />
            <span class="hint">ReDoS-proof synthesis (max quantifier 32, no lookarounds).</span>
          </div>
        {:else if activeCol.generator.kind === "computed"}
          <div class="field">
            <label class="section-label" for="comp-expr">Sandboxed Expression</label>
            <textarea
              id="comp-expr"
              rows="3"
              class="mono"
              bind:value={activeCol.generator.expression}
              oninput={onSchemaChange}
            ></textarea>
            <span class="hint">Whitelisted pure AST functions: if, round, abs, min, max, clamp, lower, upper, concat.</span>
          </div>
        {:else if activeCol.generator.kind === "llm"}
          <div class="field">
            <label class="section-label" for="llm-prompt">LLM Prompt (supports &#123;&#123;column&#125;&#125;)</label>
            <textarea
              id="llm-prompt"
              rows="4"
              bind:value={activeCol.generator.prompt}
              oninput={onSchemaChange}
            ></textarea>
          </div>
          <div class="field-row">
            <div class="field">
              <label class="section-label" for="llm-tok">Max Tokens</label>
              <input id="llm-tok" type="number" min="8" max="2048" class="mono" bind:value={activeCol.generator.max_tokens} oninput={onSchemaChange} />
            </div>
            <div class="field">
              <label class="section-label" for="llm-temp">Temperature ({activeCol.generator.temperature.toFixed(2)})</label>
              <input id="llm-temp" type="range" min="0" max="1.5" step="0.05" bind:value={activeCol.generator.temperature} oninput={onSchemaChange} />
            </div>
          </div>
        {:else if activeCol.generator.kind === "statistical"}
          <div class="field">
            <label class="section-label" for="stat-dist">Distribution</label>
            <select
              id="stat-dist"
              value={activeCol.generator.distribution.type}
              onchange={(e) => {
                if (activeCol.generator.kind !== "statistical") return;
                const t = e.currentTarget.value;
                if (t === "uniform") activeCol.generator.distribution = { type: "uniform", min: 0, max: 100 };
                else if (t === "normal") activeCol.generator.distribution = { type: "normal", mean: 50, std_dev: 15 };
                else if (t === "lognormal") activeCol.generator.distribution = { type: "lognormal", mean: 3.0, sigma: 0.8 };
                else if (t === "exponential") activeCol.generator.distribution = { type: "exponential", lambda: 1.5 };
                else if (t === "poisson") activeCol.generator.distribution = { type: "poisson", lambda: 3.0 };
                else if (t === "weighted_choice") activeCol.generator.distribution = { type: "weighted_choice", choices: ["A", "B", "C"], weights: [] };
                else if (t === "boolean_rate") activeCol.generator.distribution = { type: "boolean_rate", true_probability: 0.5 };
                else if (t === "date_range") activeCol.generator.distribution = { type: "date_range", start: "2026-01-01", end: "2026-12-18" };
                else if (t === "datetime_range") activeCol.generator.distribution = { type: "datetime_range", start: "2026-01-01T00:00:00Z", end: "2026-12-18T00:00:00Z" };
                onSchemaChange();
              }}
            >
              <option value="uniform">Uniform</option>
              <option value="normal">Normal (Gaussian)</option>
              <option value="lognormal">Lognormal</option>
              <option value="exponential">Exponential</option>
              <option value="poisson">Poisson</option>
              <option value="weighted_choice">Weighted Categories</option>
              <option value="boolean_rate">Boolean Probability</option>
              <option value="date_range">Date Range</option>
              <option value="datetime_range">Datetime Range</option>
            </select>
          </div>
          {#if activeCol.generator.distribution.type === "weighted_choice"}
            <div class="field">
              <label class="section-label" for="stat-choices">Choices (comma-separated)</label>
              <input
                id="stat-choices"
                type="text"
                class="mono"
                value={activeCol.generator.distribution.choices.join(", ")}
                onchange={(e) => updateChoicesText(e.currentTarget.value)}
              />
            </div>
          {:else if activeCol.generator.distribution.type === "uniform"}
            <div class="field-row">
              <div class="field">
                <label class="section-label" for="u-min">Min</label>
                <input id="u-min" type="number" class="mono" bind:value={activeCol.generator.distribution.min} oninput={onSchemaChange} />
              </div>
              <div class="field">
                <label class="section-label" for="u-max">Max</label>
                <input id="u-max" type="number" class="mono" bind:value={activeCol.generator.distribution.max} oninput={onSchemaChange} />
              </div>
            </div>
          {:else if activeCol.generator.distribution.type === "normal"}
            <div class="field-row">
              <div class="field">
                <label class="section-label" for="n-mean">Mean</label>
                <input id="n-mean" type="number" step="0.1" class="mono" bind:value={activeCol.generator.distribution.mean} oninput={onSchemaChange} />
              </div>
              <div class="field">
                <label class="section-label" for="n-std">Std Dev</label>
                <input id="n-std" type="number" step="0.1" min="0.01" class="mono" bind:value={activeCol.generator.distribution.std_dev} oninput={onSchemaChange} />
              </div>
            </div>
          {:else if activeCol.generator.distribution.type === "lognormal"}
            <div class="field-row">
              <div class="field">
                <label class="section-label" for="ln-mean">Mu</label>
                <input id="ln-mean" type="number" step="0.1" class="mono" bind:value={activeCol.generator.distribution.mean} oninput={onSchemaChange} />
              </div>
              <div class="field">
                <label class="section-label" for="ln-sigma">Sigma</label>
                <input id="ln-sigma" type="number" step="0.05" min="0.01" class="mono" bind:value={activeCol.generator.distribution.sigma} oninput={onSchemaChange} />
              </div>
            </div>
          {:else if activeCol.generator.distribution.type === "poisson" || activeCol.generator.distribution.type === "exponential"}
            <div class="field">
              <label class="section-label" for="p-lambda">Lambda</label>
              <input id="p-lambda" type="number" step="0.1" min="0.01" class="mono" bind:value={activeCol.generator.distribution.lambda} oninput={onSchemaChange} />
            </div>
          {:else if activeCol.generator.distribution.type === "boolean_rate"}
            <div class="field">
              <label class="section-label" for="b-prob">True Probability ({Math.round(activeCol.generator.distribution.true_probability * 100)}%)</label>
              <input id="b-prob" type="range" min="0" max="1" step="0.01" bind:value={activeCol.generator.distribution.true_probability} oninput={onSchemaChange} />
            </div>
          {:else if activeCol.generator.distribution.type === "date_range" || activeCol.generator.distribution.type === "datetime_range"}
            <div class="field">
              <label class="section-label" for="d-start">Start</label>
              <input id="d-start" type="text" class="mono" bind:value={activeCol.generator.distribution.start} oninput={onSchemaChange} />
            </div>
            <div class="field">
              <label class="section-label" for="d-end">End</label>
              <input id="d-end" type="text" class="mono" bind:value={activeCol.generator.distribution.end} oninput={onSchemaChange} />
            </div>
          {/if}
        {/if}

        <div class="divider"></div>

        <div class="field-row">
          <label class="check-label">
            <input type="checkbox" bind:checked={activeCol.nullable} onchange={onSchemaChange} />
            Nullable
          </label>
          <label class="check-label">
            <input type="checkbox" bind:checked={activeCol.unique} onchange={onSchemaChange} />
            Unique
          </label>
        </div>

        {#if activeCol.nullable}
          <div class="field">
            <label class="section-label" for="col-null">Null Rate ({Math.round(activeCol.null_rate * 100)}%)</label>
            <input id="col-null" type="range" min="0" max="0.5" step="0.01" bind:value={activeCol.null_rate} oninput={onSchemaChange} />
          </div>
        {/if}

        <div class="field">
          <label class="section-label" for="col-desc">Description</label>
          <input id="col-desc" type="text" bind:value={activeCol.description} oninput={onSchemaChange} />
        </div>
      </div>
    {/if}
  </aside>
</div>

<style>
  h2.section-label { margin: 0; }

  .studio-grid {
    display: grid;
    grid-template-columns: 256px minmax(0, 1fr) 312px;
    height: 100%;
    min-height: 0;
  }

  .pane {
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--bg-surface);
  }

  .left-pane {
    border-right: 1px solid var(--border-hairline);
    background: var(--bg-canvas);
  }

  .right-pane {
    border-left: 1px solid var(--border-hairline);
  }

  .pane-head {
    height: 36px;
    padding: 0 12px;
    border-bottom: 1px solid var(--border-hairline);
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-shrink: 0;
  }

  .outline-head {
    border-top: 1px solid var(--border-hairline);
  }

  .template-list,
  .outline-list {
    padding: 6px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    overflow-y: auto;
  }

  .template-list {
    max-height: 44%;
  }

  .outline-list {
    flex: 1;
  }

  .template-item {
    border: 1px solid transparent;
    background: transparent;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    padding: 7px 8px;
    text-align: left;
  }

  .template-item:hover {
    background: var(--bg-elevated);
  }

  .template-item.active {
    background: var(--bg-active);
    border-color: var(--accent);
  }

  .tmpl-name {
    font-weight: 500;
    font-size: 12.5px;
  }

  .tmpl-meta {
    font-size: 11px;
    color: var(--text-muted);
  }

  .outline-item {
    border: 1px solid transparent;
    background: transparent;
    justify-content: space-between;
    padding: 5px 8px;
  }

  .outline-item.selected {
    background: var(--bg-active);
    color: var(--text-primary);
  }

  .col-title {
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .dtype-tag {
    font-size: 11px;
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .context-bar {
    display: flex;
    gap: 10px;
    padding: 10px 14px 6px;
    align-items: flex-end;
  }

  .ctx-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .ctx-field.grow {
    flex: 1;
  }

  .rows-field {
    width: 296px;
  }

  .seed-field {
    width: 96px;
  }

  .row-controls {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .quick-pills {
    display: flex;
    align-items: center;
    gap: 3px;
  }

  .pill {
    padding: 4px 7px;
    font-size: 11px;
    white-space: nowrap;
  }

  .pill.active {
    background: var(--accent-subtle);
    border-color: var(--accent);
    color: var(--accent-text);
  }

  .desc-row {
    padding: 0 14px 10px;
    border-bottom: 1px solid var(--border-hairline);
  }

  .validation-banner {
    margin: 8px 14px 0;
    padding: 7px 10px;
    border-radius: 5px;
    background: var(--status-err-bg);
    border: 1px solid var(--status-err);
    color: var(--status-err);
    font-size: 12px;
  }

  .table-wrap {
    flex: 1;
    overflow: auto;
  }

  .col-table {
    width: 100%;
    border-collapse: collapse;
    table-layout: fixed;
  }

  .col-table th {
    position: sticky;
    top: 0;
    background: var(--bg-elevated);
    border-bottom: 1px solid var(--border-hairline);
    padding: 7px 10px;
    text-align: left;
    font-size: 11px;
    font-weight: 600;
    color: var(--text-muted);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .col-table td {
    padding: 7px 10px;
    border-bottom: 1px solid var(--border-hairline);
    vertical-align: middle;
  }

  .col-table tbody tr {
    cursor: pointer;
  }

  .col-table tbody tr:hover {
    background: var(--bg-hover);
  }

  .col-table tbody tr.selected {
    background: var(--bg-active);
  }

  .name-col,
  .name-cell {
    width: 168px;
  }

  .type-col {
    width: 96px;
  }

  .engine-col {
    width: 118px;
  }

  .name-cell {
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .rule-cell {
    font-size: 11.5px;
    color: var(--text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .col-table th.num-col,
  .col-table td.num-col {
    width: 76px;
    text-align: right;
    white-space: nowrap;
  }

  .col-table th.act-col,
  .col-table td.act-col {
    width: 82px;
    text-align: right;
    white-space: nowrap;
  }

  .dtype-chip,
  .engine-chip {
    display: inline-block;
    padding: 2px 6px;
    border-radius: 4px;
    font-size: 11px;
  }

  .dtype-chip {
    background: var(--bg-elevated);
    border: 1px solid var(--border-hairline);
    color: var(--text-secondary);
  }

  .badge-local {
    background: var(--badge-local-bg);
    color: var(--badge-local-fg);
  }

  .badge-llm {
    background: var(--badge-llm-bg);
    color: var(--badge-llm-fg);
  }

  .badge-comp {
    background: var(--badge-comp-bg);
    color: var(--badge-comp-fg);
  }

  .table-footer {
    padding: 8px 14px;
    border-top: 1px solid var(--border-hairline);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .footer-hint {
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .inspector-col {
    font-size: 12px;
    color: var(--accent-text);
  }

  .inspector-body {
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 11px;
    overflow-y: auto;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .field-row {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }

  .check-label {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    cursor: pointer;
  }

  .divider {
    height: 1px;
    background: var(--border-hairline);
    margin: 2px 0;
  }

  .hint {
    font-size: 11px;
    color: var(--text-muted);
  }

  .icon-only {
    padding: 4px;
  }
</style>
