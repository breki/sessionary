"use strict";
function routeURL(path, params = {}) {
  const url = new URL(path, location.origin);
  for (const [key, value] of Object.entries(params)) if (value != null) url.searchParams.set(key, value);
  if (token) url.hash = token;
  return url;
}
function routeLink(text, url) {
  const link = node("a", text);
  link.href = url.href;
  link.dataset.route = "";
  return link;
}
function navigateRoute(url, replace = false, focusId) {
  history[replace ? "replaceState" : "pushState"](null, "", url);
  renderRoute();
  if (focusId) $(focusId)?.focus();
  else if (url.pathname === "/session") {
    $("session-title").focus({ preventScroll: true });
    window.scrollTo(0, 0);
  }
}
function changeQuery(updates, replace = false, focusId) {
  const url = new URL(location.href);
  for (const [key, value] of Object.entries(updates)) {
    if (value == null || value === "") url.searchParams.delete(key);
    else url.searchParams.set(key, value);
  }
  navigateRoute(url, replace, focusId);
}
function renderRoute() {
  const url = new URL(location.href);
  if (["/", "/sessions"].includes(url.pathname) || (url.pathname === "/paths" && url.searchParams.has("session"))) {
    url.pathname = url.searchParams.has("session") ? "/session" : "/paths";
    for (const key of ["from", "group", "decision", "order"]) url.searchParams.delete(key);
    history.replaceState(null, "", url);
    return renderRoute();
  }
  const page = ["/trash", "/session"].includes(url.pathname) ? url.pathname.slice(1) : "paths";
  $("session-view").hidden = page !== "session";
  for (const id of ["session-conversation", "session-metadata", "session-actions"]) $(id).replaceChildren();
  for (const name of ["paths", "trash"]) {
    $(name + "-view").hidden = name !== page;
    const link = $(name + "-tab");
    link.href = routeURL("/" + name).href;
    if (name === page) link.setAttribute("aria-current", "page");
    else link.removeAttribute("aria-current");
  }
  if (page === "session") renderSessionPage(url);
  else if (page === "trash") { renderTrash(); document.title = "Trash · Sessionary"; }
  else renderPaths(url);
}
function initializeRoutes() {
  initializePathSelection();
  const url = new URL(location.href);
  if (token) url.hash = token;
  history.replaceState(null, "", url);
  document.addEventListener("click", event => {
    const link = event.target.closest("a[data-route]");
    if (!link || event.button !== 0 || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
    event.preventDefault();
    if (!busy) navigateRoute(new URL(link.href));
  });
  window.addEventListener("popstate", renderRoute);
  for (const id of ["path-search", "path-provider"]) $(id).addEventListener(id === "path-search" ? "input" : "change", () => {
    changeQuery({ q: $("path-search").value, provider: $("path-provider").value, session: null }, true, id);
  });
  renderRoute();
}
