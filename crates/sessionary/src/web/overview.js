"use strict";
let overviewSelected = new Set();
let overviewGroups = [];
function overviewEligible(group) { return group.items; }
function overviewSelectionColumn() {
  return { key: "selection", label: "Select", header: th => {
    const all = node("input");
    all.type = "checkbox";
    all.id = "paths-select-all";
    all.setAttribute("aria-label", "Select visible paths");
    all.title = "Select or deselect sessions in all visible path rows.";
    all.addEventListener("change", () => {
      for (const group of overviewGroups) for (const item of overviewEligible(group)) {
        if (all.checked) overviewSelected.add(item.key); else overviewSelected.delete(item.key);
      }
      overviewSelectionState();
    });
    th.append(all);
  }, render: (group, td) => {
    const checkbox = node("input");
    checkbox.type = "checkbox";
    checkbox.dataset.overviewPath = group.path;
    checkbox.setAttribute("aria-label", `Select path ${group.path || "No recorded directory"}`);
    checkbox.addEventListener("change", () => {
      for (const item of overviewEligible(group)) {
        if (checkbox.checked) overviewSelected.add(item.key); else overviewSelected.delete(item.key);
      }
      overviewSelectionState();
    });
    td.append(checkbox);
  } };
}
function overviewSelectionState() {
  const available = new Set(view.sessions.map(i => i.key));
  overviewSelected = new Set([...overviewSelected].filter(key => available.has(key)));
  const visible = overviewGroups.flatMap(overviewEligible);
  const visibleKeys = new Set(visible.map(i => i.key));
  const chosen = view.sessions.filter(i => overviewSelected.has(i.key));
  const paths = new Set(chosen.map(pathSessionKey));
  const hidden = chosen.filter(i => !visibleKeys.has(i.key)).length;
  $("paths-selected-count").textContent = `${paths.size} ${paths.size === 1 ? "path" : "paths"} selected · ${chosen.length} ${chosen.length === 1 ? "session" : "sessions"} to move${hidden ? ` (${hidden} hidden by filters)` : ""}`;
  const all = $("paths-select-all");
  if (all) {
    const count = visible.filter(i => overviewSelected.has(i.key)).length;
    all.checked = visible.length > 0 && count === visible.length;
    all.indeterminate = count > 0 && count < visible.length;
    all.disabled = busy || !visible.length;
  }
  const groups = new Map(overviewGroups.map(g => [g.path, g]));
  for (const checkbox of document.querySelectorAll("input[data-overview-path]")) {
    const items = overviewEligible(groups.get(checkbox.dataset.overviewPath));
    const count = items.filter(i => overviewSelected.has(i.key)).length;
    checkbox.checked = items.length > 0 && count === items.length;
    checkbox.indeterminate = count > 0 && count < items.length;
    checkbox.disabled = busy || !items.length;
    checkbox.title = "Select or deselect sessions in this path row.";
  }
  $("paths-clear-selection").disabled = busy || !chosen.length;
  $("paths-select-missing").disabled = busy || !visible.some(i => i.session.directory_status === "missing");
  const remove = $("paths-move-selected");
  remove.disabled = busy || !chosen.length || chosen.length > 1000 || view.warnings.length > 0;
  remove.title = view.warnings.length ? "Refresh a complete inventory before removal." : chosen.length > 1000 ? "Select at most 1,000 sessions per move." : "Move the selected conversation files to recoverable Trash immediately.";
}
function initializeOverviewSelection() {
  $("paths-select-missing").addEventListener("click", () => {
    overviewSelected = new Set(overviewGroups.flatMap(overviewEligible).filter(i => i.session.directory_status === "missing").map(i => i.key));
    overviewSelectionState();
  });
  $("paths-clear-selection").addEventListener("click", () => { overviewSelected.clear(); overviewSelectionState(); });
  $("paths-move-selected").addEventListener("click", () => work(async () => {
    const result = await api("trash-paths", { keys: [...overviewSelected], confirm: true });
    applyView(result.view, outcomes(result.results));
  }, "Moving sessions in selected paths to Trash…"));
}
