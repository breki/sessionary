"use strict";
function sessionURL(key, source = new URL(location.href)) {
  const url = new URL(source);
  url.searchParams.delete("from");
  url.pathname = "/session";
  url.searchParams.set("session", key);
  if (token) url.hash = token;
  return url;
}
function sessionParentURL(url) {
  const parent = new URL(url);
  parent.pathname = "/paths";
  for (const key of ["session", "messages", "from", "group", "decision", "order"]) parent.searchParams.delete(key);
  if (token) parent.hash = token;
  return parent;
}
function renderSessionPage(url) {
  const item = view.sessions.find(i => i.key === url.searchParams.get("session"));
  const parent = sessionParentURL(url);
  const breadcrumb = $("session-breadcrumb");
  breadcrumb.replaceChildren(routeLink(parent.searchParams.has("path") ? "Back to path" : "Back to paths", parent));
  if (parent.searchParams.has("path")) breadcrumb.append(routeLink("All paths", routeURL("/paths")));
  $("session-title").textContent = item?.session.title || "Session unavailable";
  document.title = `${item?.session.title || "Session unavailable"} · Sessionary`;
  $("session-unavailable").hidden = !!item;
  $("session-layout").hidden = !item;
  $("session-removal-help").hidden = !item;
  if (!item) return;
  const remove = moveToTrashButton(item, () => navigateRoute(parent));
  remove.setAttribute("aria-describedby", "session-removal-help");
  $("session-actions").append(remove);
  $("session-removal-help").textContent = view.warnings.length
    ? "Removal is disabled while the inventory is incomplete. Refresh inventory first."
    : "Moves conversation files to recoverable Trash immediately. Close this session in its provider first.";
  $("session-conversation").append(conversationPanel(item));
  $("session-metadata").append(sessionDetails(item));
}
function sessionDetails(item) {
  const s = item.session;
  const details = node("section");
  details.append(node("h3", "Session details"));
  const dl = node("dl");
  const changes = s.git?.changes;
  const resume = /^[A-Za-z0-9][A-Za-z0-9_-]{0,127}$/.test(s.id) ? `${s.provider === "codex" ? "codex resume" : "claude --resume"} ${s.id}` : "Unavailable for this identifier";
  for (const [label, value] of [
    ["Session ID", `${s.provider}: ${s.id}`], ["Directory", s.cwd || "Unknown"], ["Directory state", s.directory_status],
    ["Current branch", s.git?.branch || "Unknown"], ["Recorded branch", s.recorded_branch || "Unknown"],
    ["Worktree changes", changes ? `${changes.staged} staged · ${changes.modified} modified · ${changes.untracked} untracked · ${changes.conflicts} conflicts` : s.git_error || "Not checked"],
    ["Last activity", date(s.last_activity)], ["Created", date(s.created_at)],
    ["Messages", `${s.messages.user} user / ${s.messages.assistant} assistant`], ["Exact size", s.size_bytes == null ? "Unknown" : `${s.size_bytes} bytes`], ["Resume command", resume],
  ]) { dl.append(node("dt", label), node("dd", value)); }
  details.append(dl);
  return details;
}

function moveToTrashButton(item, afterMove) {
  const remove = button("Move to Trash", () => work(async () => {
    const result = await api("trash-session", { keys: [item.key], confirm: true });
    const failed = result.results.find(r => r.error);
    applyView(result.view, failed ? outcomes(result.results) : `Moved ${item.session.title} to Trash.`);
    if (!failed) afterMove?.();
  }, "Moving session to Trash…"));
  remove.className = "danger";
  remove.disabled = view.warnings.length > 0;
  remove.title = view.warnings.length ? "Refresh a complete inventory before removal." : "Moves this session's conversation files to Trash immediately. Close it in its provider first.";
  return remove;
}
