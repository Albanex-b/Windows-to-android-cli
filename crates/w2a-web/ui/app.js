// Console w2a : client minimal sans dépendance. Toutes les données sont insérées
// via textContent (jamais innerHTML) : un rapport ne peut pas injecter de HTML.
"use strict";

const $ = (id) => document.getElementById(id);
const state = { path: "", report: null, plan: null };

function el(tag, attrs = {}, ...children) {
  const n = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k === "class") n.className = v;
    else n.setAttribute(k, v);
  }
  for (const c of children) if (c != null) n.append(c instanceof Node ? c : String(c));
  return n;
}

function clear(n) { while (n.firstChild) n.removeChild(n.firstChild); }

function kv(dl, rows) {
  clear(dl);
  for (const [k, v] of rows) {
    if (v == null || v === "") continue;
    dl.append(el("dt", {}, k), el("dd", {}, v));
  }
  dl.hidden = false;
}

async function tool(name, args) {
  const r = await fetch("/api/tool/" + name, {
    method: "POST",
    headers: { "Content-Type": "application/json", "X-W2A-Client": "ui" },
    body: JSON.stringify(args),
  });
  return r.json();
}

function showError(err) {
  const box = $("error");
  clear(box);
  if (!err) { box.hidden = true; return; }
  box.append(el("b", {}, err.code || "ERREUR"), " — ", err.message || "");
  if (err.remediation) box.append(el("div", { class: "muted" }, "→ " + err.remediation));
  box.hidden = false;
}

async function run(label, fn) {
  showError(null);
  $("busy-text").textContent = label;
  $("busy").hidden = false;
  document.querySelectorAll("button").forEach((b) => (b.dataset.was = b.disabled, b.disabled = true));
  try {
    const res = await fn();
    if (res && res.status === "failure") showError(res.error);
    return res;
  } catch (e) {
    showError({ code: "NETWORK", message: String(e) });
  } finally {
    $("busy").hidden = true;
    document.querySelectorAll("button").forEach((b) => (b.disabled = b.dataset.was === "true"));
    updateBuildButton();
  }
}

function phase(done, active) {
  document.querySelectorAll(".step").forEach((s) => {
    s.classList.toggle("done", done.includes(s.dataset.phase));
    s.classList.toggle("active", s.dataset.phase === active);
  });
}

// ─────────────────────────── Inspection ───────────────────────────

function renderReport(r) {
  state.report = r;
  $("report-panel").querySelector(".empty").hidden = true;
  $("report").hidden = false;
  const c = r.compatibility;
  const score = $("score");
  score.textContent = c.score;
  score.parentElement.className = "score " + (c.score >= 70 ? "ok" : c.score >= 40 ? "mid" : "low");
  $("gauge-fill").style.width = c.score + "%";
  $("proj-name").textContent = r.metadata.project_name;
  $("proj-kind").textContent =
    `${r.metadata.primary_kind} · ${r.metadata.build_system || "sans système de build"} · ` +
    `${r.metadata.files_analyzed}/${r.metadata.files_total} fichiers analysés · niveau ${c.level}`;
  const counts = $("counts");
  clear(counts);
  counts.append(
    el("span", { class: "c-blocker" }, `${c.blockers} bloquant(s)`),
    el("span", { class: "c-warning" }, `${c.warnings} avertissement(s)`),
    el("span", { class: "c-info" }, `${c.infos} info(s)`),
  );
  const rec = r.recommendation;
  kv($("reco"), [
    ["Méthode", rec.method + (rec.alternatives.length ? `  (alternatives : ${rec.alternatives.join(", ")})` : "")],
    ["Rendu", rec.rendering + (rec.gui_candidate ? "  · une GUI pourrait être proposée" : "")],
    ["Effort", rec.effort],
    ["Cibles", r.targets.map((t) => `${t.name} (${t.entry.file}:${t.entry.line})`).join(", ") || "aucune"],
    ["Étapes", rec.steps.join(" → ")],
  ]);

  const f = $("findings");
  clear(f);
  if (!r.findings.length) f.append(el("p", { class: "muted" }, "Aucun constat."));
  for (const x of r.findings) {
    const ev = el("ul", { class: "ev" });
    for (const e of x.evidence) {
      ev.append(el("li", {}, el("span", { class: "loc" }, `${e.file}:${e.line}`), el("code", {}, e.snippet)));
    }
    if (x.occurrences > x.evidence.length) {
      ev.append(el("li", { class: "muted" }, `… ${x.occurrences - x.evidence.length} autre(s) occurrence(s)`));
    }
    f.append(el("details", {},
      el("summary", {},
 el("span", { class: "sev " + x.severity }, x.severity),
 el("span", { class: "sym" }, x.symbol),
        el("span", { class: "muted" }, `${x.description} · ×${x.occurrences} · ${x.rule_id}`)),
      x.android_mapping ? el("div", { class: "mapping" }, "Android : " + x.android_mapping) : null,
      ev));
  }

  const d = $("deps");
  clear(d);
  if (!r.dependencies.length) d.append(el("span", { class: "muted" }, "aucune"));
  for (const x of r.dependencies) {
    const bad = x.portability === "not_portable" && !x.windows_only;
    d.append(el("span", { class: bad ? "bad" : "", title: `${x.ecosystem} · ${x.portability}${x.windows_only ? " · Windows uniquement" : ""} · ${x.declared_in.file}:${x.declared_in.line}` },
      `${x.name}${x.version ? " " + x.version : ""}`));
  }
}

async function inspect() {
  state.path = $("path").value.trim();
  localStorage.setItem("w2a.path", state.path);
  const res = await run("Inspection (lecture seule)…", () => tool("w2a_inspect", { path: state.path }));
  if (res && res.report) {
    renderReport(res.report);
    phase(["inspect"], "plan");
  }
}

// ─────────────────────────── Plan ───────────────────────────

function renderPlan(p, warnings) {
  state.plan = p;
  kv($("plan"), [
    ["Application", `${p.label} (${p.app_id})`],
    ["Cible", `${p.target} · ${p.kind}`],
    ["Méthode / rendu", `${p.method} / ${p.rendering}`],
    ["ABI", p.abis.join(", ")],
    ["Permissions", p.permissions.join(", ") || "aucune"],
    ["Signature", p.signing],
    ["Arguments", p.args.join(" ") || "—"],
    ["SDK", `min ${p.min_sdk} · cible ${p.target_sdk}`],
    ["Sources", p.source_fingerprint.slice(0, 23) + "…"],
  ]);
  const w = $("plan-warnings");
  clear(w);
  for (const x of warnings || []) w.append(el("li", {}, x));
  $("confirm").checked = false;
  updateBuildButton();
}

async function savePlan(ev) {
  ev.preventDefault();
  if (!state.path) return showError({ code: "NO_PROJECT", message: "Inspectez d'abord un projet." });
  const fd = new FormData($("plan-form"));
  const args = { path: state.path, abis: fd.getAll("abi") };
  for (const k of ["method", "rendering", "label"]) if (fd.get(k)) args[k] = fd.get(k);
  const a = String(fd.get("args") || "").trim();
  if (a) args.args = a.split(/\s+/);
  const res = await run("Validation du plan…", () => tool("w2a_plan_conversion", args));
  if (res && res.plan) {
    renderPlan(res.plan, res.plan.warnings);
    phase(["inspect", "plan"], "build");
  }
}

function updateBuildButton() {
  $("build").disabled = !(state.plan && $("confirm").checked);
}

// ─────────────────────────── Build ───────────────────────────

function renderArtifact(res) {
  const rep = res.report || {};
  $("build-empty").hidden = true;
  $("artifact").hidden = false;
  const apk = res.apk;
  kv($("apk"), [
    ["Build", `${res.build_id} · ${res.status}`],
    ["APK", apk ? apk.path : "—"],
    ["Taille", apk ? `${apk.size_bytes.toLocaleString("fr-FR")} octets` : null],
    ["SHA-256", apk ? apk.sha256 : null],
    ["ABI", apk ? apk.abis.join(", ") : null],
    ["Signature", apk ? `${apk.signing.debug ? "debug" : "release"} (${apk.signing.schemes.join(", ")})` : null],
    ["Alignement 16 Kio", apk ? (apk.zipalign_16k ? "vérifié" : "NON") : null],
    ["Sources avant/après", rep.source_fingerprint_after
      ? (rep.source_fingerprint_before === rep.source_fingerprint_after ? "identiques (non modifiées)" : "DIFFÉRENTES")
      : null],
    ["Erreur", rep.error ? `${rep.error.code} — ${rep.error.message}` : null],
  ]);
  const tb = $("steps");
  clear(tb);
  for (const s of rep.steps || []) {
    const ok = s.ok ?? (s.status === "ok" || s.status === "success");
    tb.append(el("tr", {},
      el("td", {}, s.name),
      el("td", { class: ok ? "st-ok" : "st-ko" }, ok ? "ok" : "échec" + (s.exit_code != null ? ` (${s.exit_code})` : "")),
      el("td", {}, `${s.duration_ms} ms`),
      el("td", { class: "muted" }, s.log || "")));
  }
  const lim = $("limits");
  clear(lim);
  for (const l of rep.limits || []) lim.append(el("li", {}, l));

  const fig = $("shot-fig");
  fig.hidden = true;
  if (res.build_id) {
    const img = $("shot");
    img.onload = () => {
      fig.hidden = false;
      $("shot-cap").textContent = "Exécution sur émulateur (w2a verify)";
      phase(["inspect", "plan", "build", "proof"], null);
    };
    img.onerror = () => { fig.hidden = true; };
    img.src = `/api/shot?path=${encodeURIComponent(state.path)}&build=${encodeURIComponent(res.build_id)}&name=screen.png`;
  }
}

async function build() {
  if (!confirm("Construire l'APK à partir de ce plan ?\nLes sources ne seront pas modifiées.")) return;
  const res = await run("Build en cours (compilation, empaquetage, signature) — cela peut prendre quelques minutes…",
    () => tool("w2a_build_apk", { path: state.path, confirm: true }));
  if (res && res.build_id) {
    renderArtifact(res);
    phase(["inspect", "plan", "build"], "proof");
  }
}

async function latest() {
  state.path = $("path").value.trim();
  if (!state.path) return showError({ code: "NO_PROJECT", message: "Indiquez un dossier de projet." });
  const res = await run("Lecture du dernier build…", () => tool("w2a_get_artifact", { path: state.path }));
  if (res && res.build_id) renderArtifact(res);
}

// ─────────────────────────── Démarrage ───────────────────────────

async function health() {
  try {
    const h = await (await fetch("/api/health")).json();
    $("health").textContent = `w2a ${h.version} · ${h.tools.length} outils`;
    $("health").className = "pill success";
  } catch {
    $("health").textContent = "serveur injoignable";
    $("health").className = "pill failure";
  }
}

document.addEventListener("DOMContentLoaded", () => {
  const q = new URLSearchParams(location.search).get("path");
  $("path").value = q || localStorage.getItem("w2a.path") || "";
  $("project").addEventListener("submit", (e) => { e.preventDefault(); inspect(); });
  $("plan-form").addEventListener("submit", savePlan);
  $("confirm").addEventListener("change", updateBuildButton);
  $("build").addEventListener("click", build);
  $("latest").addEventListener("click", latest);
  phase([], "inspect");
  health();
  if (q && new URLSearchParams(location.search).has("auto")) {
    inspect().then(() => latest());
  }
});
