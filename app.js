const THEMES = {
  graphite: { src: "assets/preview/studio_graphite.png", label: "Schema Studio (Graphite)" },
  paper: { src: "assets/preview/grid_paper.png", label: "Quality & Grid (Paper)" },
  nordic: { src: "assets/preview/providers_nordic.png", label: "Provider Hub (Nordic)" },
};

function setTheme(theme) {
  document.documentElement.setAttribute("data-theme", theme);
  document.querySelectorAll(".theme-switch button").forEach((b) => {
    b.classList.toggle("active", b.dataset.theme === theme);
  });
  setShowcase(theme);
}

function setShowcase(theme) {
  const info = THEMES[theme] || THEMES.graphite;
  const img = document.getElementById("showcase-img");
  const cap = document.getElementById("showcase-caption");
  img.src = info.src;
  img.alt = `Zylthra v3 — ${info.label}`;
  cap.textContent = info.label;
  document.querySelectorAll(".showcase-tabs button").forEach((b) => {
    b.classList.toggle("active", b.dataset.shot === theme);
  });
}

function mulberry32(seed) {
  let a = (seed | 0) >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const NAMES = [
  "Nora Halvorsen", "Marcus Okafor", "Sora Takahashi", "Priya Patel",
  "Lukas Lindqvist", "Amara Moreau", "Kenji Sato", "Nadia Castillo",
];
const TIERS = ["free", "pro", "enterprise"];
const SCHEMAS = {
  tickets: ["ticket_id", "customer_name", "customer_email", "plan_tier", "response_minutes", "sla_breached"],
  orders: ["order_id", "sku", "unit_price", "quantity", "order_total"],
};

let currentRows = [];
let currentCols = [];

function generateRows() {
  const kind = document.getElementById("pg-schema").value;
  const seed = Number(document.getElementById("pg-seed").value) || 42;
  const count = Math.min(25, Math.max(3, Number(document.getElementById("pg-rows").value) || 8));
  const rng = mulberry32(seed);
  currentCols = SCHEMAS[kind];
  currentRows = [];

  for (let i = 0; i < count; i++) {
    if (kind === "tickets") {
      const name = NAMES[Math.floor(rng() * NAMES.length)];
      const slug = name.toLowerCase().replace(/\s+/g, ".");
      const tier = TIERS[Math.floor(rng() * TIERS.length)];
      const resp = Number((8 + rng() * 180).toFixed(1));
      const breached = tier === "enterprise" ? resp > 30 : resp > 120;
      currentRows.push({
        ticket_id: `TCK-${String(1001 + i).padStart(6, "0")}`,
        customer_name: name,
        customer_email: `${slug}${10 + i}@northstar.example`,
        plan_tier: tier,
        response_minutes: resp,
        sla_breached: breached,
      });
    } else {
      const a = String.fromCharCode(65 + Math.floor(rng() * 26));
      const b = String.fromCharCode(65 + Math.floor(rng() * 26));
      const num = Math.floor(1000 + rng() * 9000);
      const price = Number((12 + rng() * 240).toFixed(2));
      const qty = Math.max(1, Math.floor(1 + rng() * 6));
      currentRows.push({
        order_id: `ORD-${String(50000 + i).padStart(7, "0")}`,
        sku: `${a}${b}-${num}`,
        unit_price: price,
        quantity: qty,
        order_total: Number((price * qty).toFixed(2)),
      });
    }
  }

  const head = document.getElementById("pg-head");
  const body = document.getElementById("pg-body");
  head.innerHTML = `<tr>${currentCols.map((c) => `<th>${c}</th>`).join("")}</tr>`;
  body.innerHTML = currentRows
    .map(
      (r) =>
        `<tr>${currentCols
          .map((c) => {
            const v = r[c];
            const isNum = typeof v === "number";
            return `<td class="${isNum ? "num mono" : "mono"}">${String(v)}</td>`;
          })
          .join("")}</tr>`
    )
    .join("");
}

function downloadBlob(content, filename, type) {
  const blob = new Blob([content], { type });
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = filename;
  a.click();
  URL.revokeObjectURL(a.href);
}

function csvCell(v) {
  const s = String(v);
  const safe = /^[=+\-@\t\r\n]/.test(s) && Number.isNaN(Number(s)) ? `'${s}` : s;
  return `"${safe.replace(/"/g, '""')}"`;
}

document.addEventListener("DOMContentLoaded", () => {
  document.querySelectorAll(".theme-switch button").forEach((b) => {
    b.addEventListener("click", () => setTheme(b.dataset.theme));
  });
  document.querySelectorAll(".showcase-tabs button").forEach((b) => {
    b.addEventListener("click", () => setShowcase(b.dataset.shot));
  });
  document.getElementById("showcase-img").addEventListener("click", () => {
    const dlg = document.getElementById("lightbox");
    document.getElementById("lightbox-img").src = document.getElementById("showcase-img").src;
    dlg.showModal();
  });
  document.getElementById("lightbox").addEventListener("click", (e) => {
    if (e.target.id === "lightbox") e.target.close();
  });
  document.getElementById("pg-run").addEventListener("click", generateRows);
  document.getElementById("pg-schema").addEventListener("change", generateRows);
  document.getElementById("pg-csv").addEventListener("click", () => {
    const header = currentCols.join(",");
    const lines = currentRows.map((r) => currentCols.map((c) => csvCell(r[c])).join(","));
    downloadBlob(`${header}\n${lines.join("\n")}\n`, "zylthra-sample.csv", "text/csv");
  });
  document.getElementById("pg-jsonl").addEventListener("click", () => {
    const text = currentRows.map((r) => JSON.stringify(r)).join("\n") + "\n";
    downloadBlob(text, "zylthra-sample.jsonl", "application/x-ndjson");
  });
  generateRows();
});
