"use strict";
const $ = id => document.getElementById(id);
const token = (() => {
  let value = /^[a-f0-9]{48}$/i.test(location.hash.slice(1)) ? location.hash.slice(1) : "";
  try {
    value ||= sessionStorage.getItem("sessionary-token") || "";
    if (value) sessionStorage.setItem("sessionary-token", value);
  } catch { /* The fragment also authenticates when browser storage is disabled. */ }
  return value;
})();
let view = { sessions: [], trash: [], warnings: [] };
let trashSelected = new Set();
let pendingPurge = [];
let busy = false;
const sizes = bytes => bytes == null ? "Unknown size" : new Intl.NumberFormat(undefined, { style: "unit", unit: bytes >= 1048576 ? "megabyte" : "kilobyte", maximumFractionDigits: 1 }).format(bytes / (bytes >= 1048576 ? 1048576 : 1024));
const date = value => value ? new Date(value).toLocaleString() : "Unknown date";
const node = (tag, text, cls) => {
  const element = document.createElement(tag);
  if (text != null) element.textContent = text;
  if (cls) element.className = cls;
  return element;
};
function button(text, action) {
  const result = node("button", text);
  result.addEventListener("click", action);
  return result;
}
async function api(path, body) {
  const response = await fetch(`/api/${path}`, {
    method: body === undefined ? "GET" : "POST",
    headers: { "X-Sessionary-Token": token, ...(body === undefined ? {} : { "Content-Type": "application/json" }) },
    ...(body === undefined ? {} : { body: JSON.stringify(body) }),
  });
  const text = await response.text();
  let value;
  try { value = JSON.parse(text); } catch { throw new Error(text); }
  if (!response.ok) throw new Error(value.error || "Request failed");
  return value;
}
function lockWorkspace(active, label) {
  const dialog = $("busy-dialog");
  if (active) {
    $("busy-title").textContent = label;
    $("busy-progress").hidden = true;
    if (dialog.open) dialog.close();
    dialog.showModal();
  }
  $("workspace").inert = active;
  $("workspace").setAttribute("aria-busy", String(active));
  $("workspace-controls").disabled = active;
  document.querySelectorAll("dialog:not(#busy-dialog)").forEach(other => { other.inert = active; });
  if (!active) dialog.close();
}
async function work(action, label = "Working…") {
  if (busy) return;
  busy = true;
  lockWorkspace(true, label);
  try { await action(); } catch (error) {
    $("message").textContent = error.message;
    document.querySelectorAll("dialog[open]:not(#busy-dialog)").forEach(dialog => dialog.close());
  } finally {
    busy = false;
      trashState();
    pathSelectionState();
    overviewSelectionState();
    lockWorkspace(false);
  }
}
function scanProgress(progress) {
  const phase = {
    discovering: "Finding conversation files",
    reading: `${progress.files_read} conversation ${progress.files_read === 1 ? "file" : "files"} read${progress.files_reused ? ` · ${progress.files_reused} reused` : ""}`,
    checking_directories: "Checking working directories",
    checking_git: `Checking Git directories: ${progress.directories_checked} / ${progress.directories_total}`,
    complete: "Scan complete",
  }[progress.phase];
  $("busy-progress").textContent = `${progress.sessions_detected} ${progress.sessions_detected === 1 ? "session" : "sessions"} detected · ${phase}`;
}
async function scanInventory(cached = false) {
  const response = await fetch(cached ? "/api/load" : "/api/scan", { headers: { "X-Sessionary-Token": token } });
  if (!response.ok) {
    const text = await response.text();
    let error;
    try { error = JSON.parse(text).error; } catch { error = text; }
    throw new Error(error || "Inventory request failed");
  }
  const reader = response.body.getReader();
  const decoder = new TextDecoder();
  let pending = "";
  let result;
  function consume(line) {
    if (!line.trim()) return;
    const event = JSON.parse(line);
    if (event.error) throw new Error(event.error);
    if (event.progress) scanProgress(event.progress);
    if (event.view) result = event.view;
  }
  try {
    while (true) {
      const { value, done } = await reader.read();
      pending += decoder.decode(value, { stream: !done });
      const lines = pending.split("\n");
      pending = lines.pop();
      for (const line of lines) consume(line);
      if (done) { consume(pending); break; }
    }
  } finally { reader.releaseLock(); }
  if (!result) throw new Error("Inventory connection ended before the scan finished. Try Refresh inventory.");
  return result;
}
async function refresh(message, cached = false) {
  $("busy-title").textContent = view.generated_at ? "Refreshing inventory…" : "Building inventory…";
  $("busy-progress").hidden = false;
  scanProgress({ phase: "discovering", sessions_detected: 0 });
  applyView(await scanInventory(cached), message);
}
function sessionStorageSummary(items) {
  const known = items.filter(i => i.session.size_bytes != null);
  const bytes = known.reduce((sum, i) => sum + i.session.size_bytes, 0);
  const unknown = items.length - known.length;
  return { bytes, storage: unknown
    ? `${sizes(bytes)} known + ${unknown} unknown ${unknown === 1 ? "size" : "sizes"}`
    : `${sizes(bytes)} total` };
}
function applyView(next, message) {
  view = next;
  trashSelected = new Set([...trashSelected].filter(id => view.trash.some(item => item.id === id)));
  $("trash-count").textContent = view.trash.length;
  $("warnings").hidden = !view.warnings.length;
  $("warnings").textContent = `Removal is disabled while the scan is incomplete.\n${view.warnings.join("\n")}`;
  const snapshot = view.cached ? "Saved inventory" : "Updated";
  const summary = message || `${view.sessions.length} sessions · ${sessionStorageSummary(view.sessions).storage} · ${snapshot} ${date(view.generated_at)}${view.cached ? " · Refresh inventory to check for changes" : ""}`;
  $("message").textContent = `${summary}${view.cache_warning ? ` · ${view.cache_warning}` : ""}`;
  renderRoute();
}
function visibleTrash() {
  const id = location.pathname === "/trash" ? new URL(location.href).searchParams.get("session") : null;
  return view.trash.filter(item => !id || item.id === id);
}
function renderTrash() {
  $("trash-list").replaceChildren();
  $("trash-breadcrumb").replaceChildren();
  const specific = new URL(location.href).searchParams.has("session");
  if (specific) $("trash-breadcrumb").append(routeLink("All trash", routeURL("/trash")));
  const items = visibleTrash();
  if (!items.length) $("trash-list").append(node("p", specific ? "This trashed session is no longer available." : "Trash is empty."));
  for (const item of items) {
    const row = node("article", null, "session session-top");
    const checkbox = node("input");
    checkbox.type = "checkbox";
    checkbox.setAttribute("aria-label", `Select trashed ${item.title}`);
    checkbox.checked = trashSelected.has(item.id);
    checkbox.addEventListener("change", () => { checkbox.checked ? trashSelected.add(item.id) : trashSelected.delete(item.id); trashState(); });
    const content = node("div");
    content.append(routeLink(item.title, routeURL("/trash", { session: item.id })), node("p", `${item.key} · ${sizes(item.size_bytes)} · Prepared ${date(item.trashed_at)}`, "meta"));
    row.append(checkbox, content);
    $("trash-list").append(row);
  }
  trashState();
}
function trashState() {
  const items = visibleTrash();
  $("trash-all").checked = items.length > 0 && items.every(item => trashSelected.has(item.id));
  $("restore").disabled = $("purge").disabled = busy || !trashSelected.size;
}
function outcomes(results) {
  const failures = results.filter(result => result.error);
  return `${results.length - failures.length} succeeded; ${failures.length} failed.${failures.map(result => `\n${result.id}: ${result.error}`).join("")}`;
}
$("trash-all").addEventListener("change", () => {
  trashSelected = new Set($("trash-all").checked ? visibleTrash().map(item => item.id) : []);
  renderTrash();
});
$("refresh").addEventListener("click", () => work(() => refresh(), "Refreshing inventory…"));
$("restore").addEventListener("click", () => work(async () => {
  const result = await api("restore", { keys: [...trashSelected] });
  trashSelected.clear();
  applyView(result.view, outcomes(result.results));
}, "Updating sessions…"));
$("purge").addEventListener("click", () => {
  pendingPurge = [...trashSelected];
  const entries = view.trash.filter(item => pendingPurge.includes(item.id));
  $("purge-summary").textContent = `${entries.length} sessions · ${sizes(entries.reduce((sum, item) => sum + item.size_bytes, 0))}`;
  $("purge-list").replaceChildren(...entries.map(item => node("li", `${item.title} (${item.key})`)));
  $("purge-dialog").showModal();
});
$("cancel-purge").addEventListener("click", () => $("purge-dialog").close());
$("confirm-purge").addEventListener("click", () => work(async () => {
  const result = await api("purge", { keys: pendingPurge, confirm: true });
  $("purge-dialog").close();
  trashSelected.clear();
  applyView(result.view, outcomes(result.results));
}, "Updating sessions…"));
$("busy-dialog").addEventListener("cancel", event => event.preventDefault());
initializeRoutes();
work(() => refresh(undefined, true), "Building inventory…");
