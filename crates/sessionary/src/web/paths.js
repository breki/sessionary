"use strict";
const pathCollator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });
let pathSelected = new Set();
let pathSelectionContext = null;
let pathVisibleItems = [];
const directoryLabels = { available: "Available", missing: "Missing", not_directory: "Not a directory", inaccessible: "Inaccessible", unknown: "Unknown", mixed: "Mixed" };
function pathSessionKey(item) { return item.session.cwd || ""; }
function itemSearch(item) {
  const s = item.session;
  return [s.cwd, s.title, s.id, s.git?.branch, s.recorded_branch].join(" ").toLocaleLowerCase();
}
function sortedTable(label, columns, rows, defaultSort, defaultDirection, identity) {
  const query = new URL(location.href).searchParams;
  const sort = columns.find(c => c.key === query.get("sort") && c.value) || columns.find(c => c.key === defaultSort);
  const direction = query.get("dir") === "asc" ? 1 : query.get("dir") === "desc" ? -1 : defaultDirection;
  const table = node("table", null, "data-table");
  table.setAttribute("aria-label", label);
  const head = node("thead");
  const headings = node("tr");
  for (const column of columns) {
    const th = node("th");
    th.scope = "col";
    th.dataset.column = column.key;
    if (column.numeric) th.classList.add("numeric");
    if (column.header) column.header(th);
    else if (column.value) {
      th.setAttribute("aria-sort", column === sort ? direction === 1 ? "ascending" : "descending" : "none");
      const id = `path-sort-${column.key}`;
      const control = button(column.label, () => changeQuery({ sort: column.key, dir: column === sort && direction === 1 ? "desc" : "asc" }, false, id));
      control.id = id;
      control.setAttribute("aria-label", column.label);
      control.title = `Sort by ${column.label}`;
      th.append(control);
    } else th.textContent = column.label;
    headings.append(th);
  }
  head.append(headings);
  const body = node("tbody");
  const sorted = [...rows].sort((a, b) => {
    const av = sort.value(a), bv = sort.value(b);
    if (av == null || bv == null) return av == null && bv == null ? pathCollator.compare(identity(a), identity(b)) : av == null ? 1 : -1;
    const result = typeof av === "number" ? av === bv ? 0 : av < bv ? -1 : 1 : pathCollator.compare(av, bv);
    return result * direction || pathCollator.compare(identity(a), identity(b));
  });
  for (const item of sorted) {
    const row = node("tr");
    if (query.get("session") === identity(item)) row.classList.add("selected-session");
    for (const column of columns) {
      const cell = node("td");
      cell.dataset.column = column.key;
      if (column.numeric) cell.classList.add("numeric");
      if (column.render) column.render(item, cell);
      else cell.textContent = column.value(item) ?? "Unknown";
      row.append(cell);
    }
    body.append(row);
  }
  table.append(head, body);
  return table;
}
function renderPaths(url) {
  const query = url.searchParams;
  const specific = query.has("path");
  const selectedPath = query.get("path") || "";
  const q = (query.get("q") || "").toLocaleLowerCase().trim();
  const provider = ["codex", "claude"].includes(query.get("provider")) ? query.get("provider") : "";
  $("path-search").value = query.get("q") || "";
  $("path-provider").value = provider;
  $("path-breadcrumb").replaceChildren();
  $("path-removal-help").hidden = !specific;
  $("path-selection").hidden = !specific;
  $("paths-selection").hidden = specific;
  $("paths-selection-help").hidden = specific;
  if (!specific || pathSelectionContext !== selectedPath) pathSelected.clear();
  pathSelectionContext = specific ? selectedPath : null;
  const available = new Set(view.sessions.filter(i => pathSessionKey(i) === selectedPath).map(i => i.key));
  pathSelected = new Set([...pathSelected].filter(key => available.has(key)));
  $("path-git").hidden = !specific;
  $("path-git").replaceChildren();
  if (specific) renderPathGit(view.sessions.filter(item => pathSessionKey(item) === selectedPath), selectedPath);
  if (specific) $("path-breadcrumb").append(routeLink("All paths", routeURL("/paths")));
  const title = specific ? selectedPath || "No recorded directory" : "Paths";
  $("path-title").textContent = title;
  document.title = `${title} · Sessionary`;
  const items = view.sessions.filter(item => !provider || item.session.provider === provider);
  if (!specific) renderPathIndex(items, q);
  else renderPathSessions(items.filter(item => pathSessionKey(item) === selectedPath && itemSearch(item).includes(q)), selectedPath);
}
function renderPathGit(items, path) {
  const worktrees = new Map();
  for (const item of items) if (item.session.git) worktrees.set(item.session.git.root, item.session.git);
  if (!worktrees.size) {
    const reason = !path ? "No working directory recorded." : items.find(item => item.session.git_error)?.session.git_error || "Git checks were not run for this snapshot.";
    const unavailable = node("div", null, "worktree-status");
    unavailable.append(node("strong", "Git status unavailable"), node("span", reason, "meta"));
    $("path-git").append(unavailable);
    return;
  }
  for (const git of worktrees.values()) {
    const row = node("div", null, "worktree-status");
    row.title = `Git snapshot for ${git.root}. Changes belong to this worktree, not individual sessions.`;
    row.append(node("strong", `Current branch: ${git.branch || "Detached HEAD"}`, "worktree-branch"));
    if (git.root !== path) row.append(node("span", `Worktree: ${git.root}`, "worktree-root"));
    const c = git.changes;
    const changed = c && c.staged + c.modified + c.untracked + c.conflicts > 0;
    row.append(node("span", !c ? "Change counts unavailable" : changed
      ? `${c.staged} staged · ${c.modified} modified · ${c.untracked} untracked · ${c.conflicts} conflicts`
      : "Clean worktree", !c ? "meta" : changed ? "worktree-changes" : "worktree-clean"));
    if (git.ahead != null) row.append(node("span", `${git.ahead} ahead`, "meta"));
    if (git.behind != null) row.append(node("span", `${git.behind} behind`, "meta"));
    $("path-git").append(row);
  }
}
function pathGitStatus(items) {
  const worktrees = new Map();
  for (const { session } of items) if (session.git) worktrees.set(session.git.root, session.git);
  if (!worktrees.size) return [{ label: "—", kind: "unknown", title: "Git status unavailable" }];
  const badges = [];
  for (const git of worktrees.values()) {
    const c = git.changes;
    const changes = c && c.staged + c.modified + c.untracked + c.conflicts;
    const details = c ? `${c.staged} staged · ${c.modified} modified · ${c.untracked} untracked · ${c.conflicts} conflicts` : "Local change counts unavailable";
    const upstream = git.ahead == null ? "Unpushed commits unknown (no upstream configured)"
      : `${git.ahead} unpushed ${git.ahead === 1 ? "commit" : "commits"}, based on locally recorded upstream refs; remotes are not fetched`;
    badges.push({ label: !c ? "—" : changes ? `${changes} ${changes === 1 ? "change" : "changes"}` : "clean",
      kind: !c ? "unknown" : changes ? "changes" : "clean",
      title: `${git.root}: ${details}. ${upstream}. Changes belong to this worktree, not individual sessions.` });
    if (git.ahead !== 0) badges.push({ label: git.ahead == null ? "↑?" : `↑${git.ahead}`,
      kind: git.ahead == null ? "unknown" : "ahead", title: `${git.root}: ${upstream}.` });
  }
  return badges;
}
function renderPathIndex(items, q) {
  const groups = new Map();
  for (const item of items) {
    const path = pathSessionKey(item);
    if (!groups.has(path)) groups.set(path, { path, items: [] });
    groups.get(path).items.push(item);
  }
  const rows = [...groups.values()].filter(g => !q || g.items.some(item => itemSearch(item).includes(q))).map(g => {
    const agents = [...new Set(g.items.map(item => item.session.provider))].sort().join(" · ");
    const stamps = g.items.map(item => item.session.last_activity).filter(Boolean).sort();
    const states = [...new Set(g.items.map(item => item.session.directory_status))];
    return { ...g, count: g.items.length, agents, activity: stamps.at(-1) || null,
      bytes: g.items.every(item => item.session.size_bytes != null) ? g.items.reduce((sum, item) => sum + item.session.size_bytes, 0) : null,
      gitStatus: pathGitStatus(g.items),
      state: states.length === 1 ? states[0] : "mixed" };
  });
  overviewGroups = rows;
  const columns = [
    overviewSelectionColumn(),
    { key: "path", label: "Path", value: g => g.path, render: (g, td) => td.append(routeLink(g.path || "No recorded directory", routeURL("/paths", { path: g.path }))) },
    { key: "count", label: "Sessions", numeric: true, value: g => g.count },
    { key: "git", label: "Git status", value: g => g.gitStatus.map(badge => badge.label).join(" · "), render: (g, td) => {
      const status = node("div", null, "git-status");
      for (const badge of g.gitStatus) {
        const span = node("span", badge.label, `git-badge git-${badge.kind}`);
        span.title = badge.title;
        span.setAttribute("aria-label", badge.title);
        status.append(span);
      }
      td.append(status);
    } },
    { key: "agents", label: "Agents", value: g => g.agents },
    { key: "activity", label: "Last activity", value: g => g.activity, render: (g, td) => { td.textContent = date(g.activity); } },
    { key: "size", label: "Session size", numeric: true, value: g => g.bytes, render: (g, td) => { td.textContent = sizes(g.bytes); } },
    { key: "directory", label: "Directory", value: g => directoryLabels[g.state] || "Unknown" },
  ];
  $("path-table").replaceChildren(sortedTable("Session paths", columns, rows, "path", 1, g => g.path));
  overviewSelectionState();
  pathTotals(view.sessions, rows.flatMap(g => g.items), new Set(view.sessions.map(pathSessionKey)).size);
  $("path-empty").hidden = rows.length > 0;
  $("path-empty").textContent = "No paths match these filters.";
}
function renderPathSessions(items, path) {
  pathVisibleItems = items;
  const columns = [
    { key: "selection", label: "Select", header: th => {
      const all = node("input");
      all.type = "checkbox";
      all.id = "path-select-all";
      all.setAttribute("aria-label", "Select visible");
      all.title = "Select or deselect all visible sessions.";
      all.addEventListener("change", () => {
        for (const item of pathVisibleItems) {
          if (all.checked) pathSelected.add(item.key); else pathSelected.delete(item.key);
        }
        pathSelectionState();
      });
      th.append(all);
    }, render: (item, td) => {
      const checkbox = node("input");
      checkbox.type = "checkbox";
      checkbox.dataset.pathSession = item.key;
      checkbox.setAttribute("aria-label", `Select ${item.session.title} (${item.session.provider}: ${item.session.id})`);
      checkbox.addEventListener("change", () => {
        if (checkbox.checked) pathSelected.add(item.key); else pathSelected.delete(item.key);
        pathSelectionState();
      });
      td.append(checkbox);
    } },
    { key: "provider", label: "Agent", value: i => i.session.provider, render: (i, td) => td.append(node("span", i.session.provider.toUpperCase(), `badge ${i.session.provider}`)) },
    { key: "title", label: "Session", value: i => i.session.title, render: (i, td) => {
      const url = sessionURL(i.key);
      td.append(routeLink(i.session.title, url), node("small", i.session.id, "session-id"));
    } },
    { key: "activity", label: "Last activity", value: i => i.session.last_activity, render: (i, td) => { td.textContent = date(i.session.last_activity); } },
    { key: "created", label: "Created", value: i => i.session.created_at, render: (i, td) => { td.textContent = date(i.session.created_at); } },
    { key: "size", label: "Session size", numeric: true, value: i => i.session.size_bytes, render: (i, td) => { td.textContent = sizes(i.session.size_bytes); td.title = i.session.size_bytes == null ? "Unknown" : `${i.session.size_bytes} bytes`; } },
    { key: "user", label: "User messages", numeric: true, value: i => i.session.messages.user },
    { key: "assistant", label: "Assistant messages", numeric: true, value: i => i.session.messages.assistant },
    { key: "branch", label: "Recorded branch", value: i => i.session.recorded_branch || null },
    { key: "actions", label: "Actions", render: (i, td) => {
      td.append(moveToTrashButton(i));
    } },
  ];
  $("path-table").replaceChildren(sortedTable(`Sessions for ${path || "No recorded directory"}`, columns, items, "activity", -1, i => i.key));
  pathSelectionState();
  pathTotals(view.sessions.filter(i => pathSessionKey(i) === path), items);
  $("path-empty").hidden = items.length > 0;
  $("path-empty").textContent = qAtPath(new URL(location.href).searchParams) ? "No sessions match these filters." : "No sessions remain at this path.";

}
function qAtPath(query) { return query.get("q") || query.get("provider"); }

function pathSelectionState() {
  const eligible = pathVisibleItems;
  const keys = new Set(eligible.map(i => i.key));
  const checked = eligible.filter(i => pathSelected.has(i.key)).length;
  const hidden = [...pathSelected].filter(key => !keys.has(key)).length;
  $("path-selected-count").textContent = `${pathSelected.size} selected${hidden ? ` (${hidden} hidden by filters)` : ""}`;
  const all = $("path-select-all");
  if (all) {
    all.checked = eligible.length > 0 && checked === eligible.length;
    all.indeterminate = checked > 0 && checked < eligible.length;
    all.disabled = busy || !eligible.length;
  }
  for (const checkbox of document.querySelectorAll("input[data-path-session]")) {
    checkbox.checked = pathSelected.has(checkbox.dataset.pathSession);
    checkbox.disabled = busy || !keys.has(checkbox.dataset.pathSession);
  }
  $("path-clear-selection").disabled = busy || !pathSelected.size;
  $("path-select-older").disabled = busy || !eligible.length;
  const remove = $("path-move-selected");
  remove.disabled = busy || !pathSelected.size || pathSelected.size > 1000 || view.warnings.length > 0;
  remove.title = view.warnings.length ? "Refresh a complete inventory before removal." : pathSelected.size > 1000 ? "Select at most 1,000 sessions per move." : "Moves all selected sessions to recoverable Trash immediately. Close them in their providers first.";
}
function initializePathSelection() {
  initializeOverviewSelection();
  $("path-clear-selection").addEventListener("click", () => { pathSelected.clear(); pathSelectionState(); });
  $("path-select-older").addEventListener("click", () => {
    const cutoff = Date.now() - 7 * 86400000;
    pathSelected = new Set(pathVisibleItems.filter(i => Date.parse(i.session.last_activity) < cutoff).map(i => i.key));
    pathSelectionState();
  });
  $("path-move-selected").addEventListener("click", () => work(async () => {
    const result = await api("trash-selected", { keys: [...pathSelected], confirm: true });
    applyView(result.view, outcomes(result.results));
  }, "Moving selected sessions to Trash…"));
}


function pathTotals(all, shown, pathCount) {
  const { bytes, storage } = sessionStorageSummary(all);
  const count = $("path-count");
  count.dataset.totalBytes = bytes;
  count.dataset.totalSessions = all.length;
  count.textContent = `${pathCount == null ? "" : `${pathCount} ${pathCount === 1 ? "path" : "paths"} · `}${all.length} ${all.length === 1 ? "session" : "sessions"} · ${storage}${shown.length !== all.length ? ` · ${shown.length} shown` : ""}`;
}
