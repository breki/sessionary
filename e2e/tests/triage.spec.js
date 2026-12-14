import { test, expect } from "@playwright/test";
import { spawn, execFileSync } from "node:child_process";
import { mkdtempSync, cpSync, rmSync, existsSync, writeFileSync, readFileSync, mkdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { resolve, join } from "node:path";

const root = resolve(import.meta.dirname, "../..");
const target = process.env.CARGO_TARGET_DIR ? resolve(root, process.env.CARGO_TARGET_DIR) : join(root, "target");
const binary = join(target, "debug", process.platform === "win32" ? "sessionary.exe" : "sessionary");
let scratch;
let child;
let url;
async function start(noGit = true) {
  child = spawn(binary, ["--codex-home", join(scratch, "codex"), "--claude-home", join(scratch, "claude"), ...(noGit ? ["--no-git"] : []), "serve", "--state-dir", join(scratch, "state"), "--no-open"], { cwd: root });
  url = await new Promise((resolve, reject) => {
    let output = "";
    child.stdout.on("data", data => { output += data; if (output.includes("\n")) resolve(output.trim()); });
    child.on("error", reject);
    child.on("exit", code => reject(new Error(`Server exited ${code}`)));
  });
}
async function stop() {
  if (!child || child.exitCode !== null) return;
  const exited = new Promise(resolve => child.once("exit", resolve));
  child.kill();
  await exited;
}
test.beforeAll(() => execFileSync("cargo", ["build", "-p", "sessionary"], { cwd: root }));
test.beforeEach(async () => {
  scratch = mkdtempSync(join(tmpdir(), "sessionary-triage-browser-"));
  for (const provider of ["codex", "claude"]) cpSync(join(root, "crates/sessionary/tests/fixtures", provider), join(scratch, provider), { recursive: true });
  await start();
});
test.afterEach(async () => { await stop(); rmSync(scratch, { recursive: true, force: true }); });

test("API rejects missing tokens, cross-site requests and forged hosts", async ({ request }) => {
  const [base, token] = url.split("/#");
  expect((await request.get(`${base}/api/view`)).status()).toBe(403);
  const headers = { "X-Sessionary-Token": token };
  expect((await request.get(`${base}/api/view`, { headers })).status()).toBe(200);
  expect((await request.post(`${base}/api/preview`, { headers: { ...headers, Origin: "https://example.invalid" }, data: { keys: ["codex:codex-demo"] } })).status()).toBe(403);
  expect((await request.get(`${base}/api/view`, { headers: { ...headers, Host: "example.invalid" } })).status()).toBe(403);
  expect((await request.get(`${base}/api/view`, { headers: { ...headers, "Sec-Fetch-Site": "cross-site" } })).status()).toBe(403);
});



test("inventory loading and refreshing visibly block the workspace", async ({ page }) => {
  let release;
  let gate = new Promise(resolve => { release = resolve; });
  await page.route("**/api/{scan,load}", async route => { await gate; await route.continue(); });
  try {
    await page.goto(url);
    await expect(page.getByRole("dialog", { name: "Building inventory…", exact: true })).toBeVisible();
    await expect(page.getByRole("progressbar", { name: "Inventory operation in progress" })).toBeVisible();
    await expect(page.locator("#path-search")).toBeDisabled();
    await expect(page.locator("#refresh")).toBeDisabled();
    await expect(page.locator("#workspace")).toHaveJSProperty("inert", true);
    await page.keyboard.press("Escape");
    await expect(page.getByRole("dialog", { name: "Building inventory…", exact: true })).toBeVisible();
    release();
    await expect(page.locator("#path-search")).toBeEnabled();
    await expect(page.locator("#busy-dialog")).not.toBeVisible();
    await page.getByRole("checkbox", { name: "Select path example-project", exact: true }).check();
    gate = new Promise(resolve => { release = resolve; });
    await page.getByRole("button", { name: "Refresh inventory" }).click();
    await expect(page.getByRole("dialog", { name: "Refreshing inventory…", exact: true })).toBeVisible();
    await expect(page.locator("#path-provider")).toBeDisabled();
    await expect(page.locator("#paths-move-selected")).toBeDisabled();
    await expect(page.locator("#paths-select-all")).toBeDisabled();
    await page.screenshot({ path: join(target, "triage-refreshing.png"), fullPage: true });
    release();
    await expect(page.locator("#busy-dialog")).not.toBeVisible();
    await expect(page.locator("#paths-move-selected")).toBeEnabled();
    await expect(page.locator("#paths-selected-count")).toContainText("1 path selected · 1 session to move");
    await expect(page.locator("#refresh")).toBeFocused();
  } finally { release(); }
});


test("a failed inventory refresh releases controls and can be retried", async ({ page }) => {
  await page.goto(url);
  await expect(page.locator("#path-table tbody tr")).toHaveCount(2);
  await page.route("**/api/{scan,load}", route => route.fulfill({ status: 409, contentType: "application/json", body: JSON.stringify({ error: "Inventory unavailable" }) }));
  await page.getByRole("button", { name: "Refresh inventory" }).click();
  await expect(page.getByRole("status")).toHaveText("Inventory unavailable");
  await expect(page.locator("#busy-dialog")).not.toBeVisible();
  await expect(page.getByRole("searchbox")).toBeEnabled();
  await page.unroute("**/api/{scan,load}");
  await page.getByRole("button", { name: "Refresh inventory" }).click();
  await expect(page.getByRole("status")).toContainText("2 sessions");
  await expect(page.locator("#path-table tbody tr")).toHaveCount(2);
});


test("initial inventory errors leave Refresh available", async ({ page }) => {
  await page.route("**/api/{scan,load}", route => route.fulfill({ status: 409, contentType: "application/json", body: JSON.stringify({ error: "Initial scan failed" }) }));
  await page.goto(url);
  await expect(page.getByRole("status")).toHaveText("Initial scan failed");
  await expect(page.locator("#busy-dialog")).not.toBeVisible();
  await expect(page.locator("#refresh")).toBeEnabled();
  await page.unroute("**/api/{scan,load}");
  await page.getByRole("button", { name: "Refresh inventory" }).click();
  await expect(page.locator("#path-table tbody tr")).toHaveCount(2);
});


test("inventory counts update while the stream is still open", async ({ page, request }) => {
  const [base, token] = url.split("/#");
  const result = await request.get(`${base}/api/view`, { headers: { "X-Sessionary-Token": token } });
  const inventory = await result.json();
  await page.addInitScript(() => {
    const original = window.fetch;
    window.fetch = (...args) => {
      if (!["/api/scan", "/api/load"].includes(args[0])) return original(...args);
      return Promise.resolve(new Response(new ReadableStream({ start(controller) { window.scanController = controller; } }), { headers: { "Content-Type": "application/x-ndjson" } }));
    };
  });
  await page.goto(url);
  await page.waitForFunction(() => Boolean(window.scanController));
  await expect(page.locator("#busy-dialog")).toBeVisible();
  await page.evaluate(() => { window.scanController.enqueue(new TextEncoder().encode('{"progress":{"phase":"reading","sessions_detected":1,"files_read":1}}\n')); });
  await expect(page.locator("#busy-progress")).toHaveText("1 session detected · 1 conversation file read");
  await expect(page.locator("#path-search")).toBeDisabled();
  // Deliberately split a JSON line across reads, as TCP can do.
  await page.evaluate(() => { window.scanController.enqueue(new TextEncoder().encode('{"progress":{"phase":"checking_git","sessions_detected":2,')); });
  await page.evaluate(() => { window.scanController.enqueue(new TextEncoder().encode('"directories_checked":1,"directories_total":3}}\n')); });
  await expect(page.locator("#busy-progress")).toHaveText("2 sessions detected · Checking Git directories: 1 / 3");
  await page.screenshot({ path: join(target, "triage-live-progress.png"), fullPage: true });
  await page.evaluate(inventory => {
    window.scanController.enqueue(new TextEncoder().encode(JSON.stringify({ view: inventory }) + "\n"));
    window.scanController.close();
  }, inventory);
  await expect(page.locator("#busy-dialog")).not.toBeVisible();
  await expect(page.locator("#path-table tbody tr")).toHaveCount(2);
});


test("an interrupted progress stream reports an error and unlocks controls", async ({ page }) => {
  await page.route("**/api/{scan,load}", route => route.fulfill({ contentType: "application/x-ndjson", body: '{"progress":{"phase":"reading","sessions_detected":1,"files_read":1}}\n' }));
  await page.goto(url);
  await expect(page.getByRole("status")).toContainText("Inventory connection ended before the scan finished");
  await expect(page.locator("#busy-dialog")).not.toBeVisible();
  await expect(page.locator("#refresh")).toBeEnabled();
});


test("paths link to sortable session tables and support direct removal", async ({ page }) => {
  const source = join(scratch, "codex/sessions/2026/01/01/rollout-demo.jsonl");
  const second = readFileSync(source, "utf8").replaceAll("codex-demo", "codex-second");
  writeFileSync(join(scratch, "codex/sessions/second.jsonl"), second + '{"type":"response_item","payload":{"type":"message","role":"user","content":"second message"}}\n');
  writeFileSync(join(scratch, "codex/session_index.jsonl"), readFileSync(join(scratch, "codex/session_index.jsonl"), "utf8") + JSON.stringify({ id: "codex-second", thread_name: "Another session" }) + "\n");
  await page.goto(url);
  await page.getByRole("link", { name: "Paths", exact: true }).click();
  const paths = page.getByRole("table", { name: "Session paths", exact: true });
  await expect(paths.getByRole("row")).toHaveCount(3);
  await page.screenshot({ path: join(target, "paths-index.png"), fullPage: true });
  await expect(paths.getByRole("row").filter({ hasText: "example-project" })).toContainText("2");
  await page.getByRole("link", { name: "example-project", exact: true }).click();
  const table = page.getByRole("table", { name: "Sessions for example-project", exact: true });
  await expect(table.locator("tbody tr")).toHaveCount(2);
  await table.getByRole("button", { name: "Session", exact: true }).focus();
  await page.keyboard.press("Enter");
  await expect(table.locator("tbody tr").first()).toContainText("Another session");
  await expect(table.locator('th[aria-sort="ascending"]')).toContainText("Session");
  await table.getByRole("button", { name: "User messages", exact: true }).click();
  await expect(table.locator("tbody tr").first()).toContainText("Fix the parser");
  await table.getByRole("button", { name: "User messages", exact: true }).click();
  await expect(table.locator("tbody tr").first()).toContainText("Another session");
  const requests = [];
  page.on("request", request => { if (request.url().includes("/api/")) requests.push(new URL(request.url()).pathname); });
  await table.getByRole("row").filter({ hasText: "Fix the parser" }).getByRole("button", { name: "Move to Trash", exact: true }).click();
  await expect(table.locator("tbody tr")).toHaveCount(1);
  expect(existsSync(source)).toBe(false);
  expect(requests).toEqual(["/api/trash-session"]);
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.getByRole("status")).toContainText("Moved Fix the parser to Trash.");
  await page.screenshot({ path: join(target, "paths-sessions.png"), fullPage: true });
});


test("deep links preserve encoded paths, sorting, details and authentication in new tabs", async ({ page, context }) => {
  const path = "work/team & tools/Δ #100%";
  const source = join(scratch, "codex/sessions/2026/01/01/rollout-demo.jsonl");
  const records = readFileSync(source, "utf8").trim().split("\n").map(line => JSON.parse(line));
  records[0].payload.cwd = path;
  writeFileSync(source, records.map(record => JSON.stringify(record)).join("\n") + "\n");
  await page.goto(url);
  await page.getByRole("link", { name: "Paths", exact: true }).click();
  await page.getByRole("link", { name: path, exact: true }).click();
  expect(new URL(page.url()).searchParams.get("path")).toBe(path);
  await page.getByRole("table").getByRole("button", { name: "Session size", exact: true }).click();
  await page.getByRole("link", { name: "Fix the parser", exact: true }).click();
  await expect(page.locator("#session-view")).toBeVisible();
  const deep = page.url();
  expect(new URL(deep).searchParams.get("session")).toBe("codex:codex-demo");
  expect(new URL(deep).searchParams.get("sort")).toBe("size");
  await page.reload();
  await expect(page.getByRole("complementary", { name: "Session details" })).toContainText(path);
  await expect(page.locator("#session-metadata")).toContainText("codex: codex-demo");
  const other = await context.newPage();
  await other.goto(deep);
  await expect(other.getByRole("complementary", { name: "Session details" })).toContainText(path);
  await expect(other.locator("#session-view")).toBeVisible();
  await other.close();
  await page.getByRole("link", { name: "All paths", exact: true }).click();
  await expect(page.getByRole("table", { name: "Session paths", exact: true })).toBeVisible();
  await page.goBack();
  await expect(page.locator("#session-view")).toBeVisible();
  await page.goForward();
  await expect(page.getByRole("table", { name: "Session paths", exact: true })).toBeVisible();
});


test("path grouping keeps subdirectories distinct and handles unknown and hostile metadata", async ({ page }) => {
  const source = join(scratch, "codex/sessions/2026/01/01/rollout-demo.jsonl");
  const records = readFileSync(source, "utf8").trim().split("\n").map(line => JSON.parse(line));
  const path = 'work/<img src=x onerror="window.compromised=true">';
  records[0].payload.cwd = path;
  writeFileSync(source, records.map(record => JSON.stringify(record)).join("\n") + "\n");
  const copy = structuredClone(records);
  copy[0].payload.id = "subdirectory-session";
  copy[0].payload.cwd = path + "/child";
  writeFileSync(join(scratch, "codex/sessions/child.jsonl"), copy.map(record => JSON.stringify(record)).join("\n") + "\n");
  writeFileSync(join(scratch, "codex/sessions/unknown.jsonl"), '{"type":"session_meta","payload":{"id":"unknown-directory"}}\n');
  await page.goto(url);
  await page.getByRole("link", { name: "Paths", exact: true }).click();
  await expect(page.getByRole("table").locator("tbody tr")).toHaveCount(4);
  await expect(page.getByRole("link", { name: path, exact: true })).toBeVisible();
  await expect(page.getByRole("link", { name: path + "/child", exact: true })).toBeVisible();
  await expect(page.locator("img")).toHaveCount(0);
  expect(await page.evaluate(() => window.compromised)).toBeUndefined();
  await page.getByRole("link", { name: "No recorded directory", exact: true }).click();
  expect(new URL(page.url()).searchParams.has("path")).toBe(true);
  expect(new URL(page.url()).searchParams.get("path")).toBe("");
  await expect(page.getByRole("region", { name: "Path Git status", exact: true })).toContainText("Git status unavailable");
  await expect(page.getByRole("region", { name: "Path Git status", exact: true })).toContainText("No working directory recorded");
  await page.getByRole("button", { name: "Session size", exact: true }).click();
  await page.reload();
  await expect(page.getByRole("table").locator("tbody tr")).toHaveCount(1);
  await page.setViewportSize({ width: 390, height: 844 });
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  await expect(page.getByRole("button", { name: "Move to Trash", exact: true })).toBeInViewport();
  await page.screenshot({ path: join(target, "paths-mobile.png"), fullPage: true });
});


test("path Git summary shares worktree statistics and table keeps recorded branches", async ({ page }) => {
  await stop();
  const repo = join(scratch, "repository");
  mkdirSync(repo);
  execFileSync("git", ["init", "-b", "main"], { cwd: repo });
  for (const name of ["staged.txt", "modified.txt"]) writeFileSync(join(repo, name), "baseline");
  execFileSync("git", ["add", "--", "staged.txt", "modified.txt"], { cwd: repo });
  execFileSync("git", ["-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid", "commit", "-m", "Synthetic baseline"], { cwd: repo });
  execFileSync("git", ["branch", "upstream-fixture"], { cwd: repo });
  execFileSync("git", ["branch", "--set-upstream-to=upstream-fixture"], { cwd: repo });
  execFileSync("git", ["-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid", "commit", "--allow-empty", "-m", "Unpushed fixture"], { cwd: repo });
  writeFileSync(join(repo, "staged.txt"), "staged change");
  execFileSync("git", ["add", "--", "staged.txt"], { cwd: repo });
  writeFileSync(join(repo, "modified.txt"), "unstaged change");
  writeFileSync(join(repo, "untracked.txt"), "untracked change");
  for (const [file, provider, branch] of [
    ["codex/sessions/2026/01/01/rollout-demo.jsonl", "codex", "historical-codex"],
    ["claude/projects/example/claude-demo.jsonl", "claude", "historical-claude"],
  ]) {
    const path = join(scratch, file);
    const records = readFileSync(path, "utf8").trim().split("\n").map(line => JSON.parse(line));
    for (const record of records) {
      if (provider === "codex" && record.type === "session_meta") { record.payload.cwd = repo; record.payload.git = { branch }; }
      if (provider === "claude" && record.cwd) { record.cwd = repo; record.gitBranch = branch; }
    }
    writeFileSync(path, records.map(record => JSON.stringify(record)).join("\n") + "\n");
  }
  await start(false);
  await page.goto(url);
  await page.getByRole("link", { name: "Paths", exact: true }).click();
  const index = page.getByRole("table");
  await expect(index.getByRole("columnheader", { name: "Git status", exact: true })).toBeVisible();
  await expect(index.locator('td[data-column="git"] .git-badge')).toHaveText(["3 changes", "↑1"]);
  await expect(index.locator('td[data-column="git"] .git-changes')).toHaveAttribute("title", /1 staged · 1 modified · 1 untracked · 0 conflicts/);
  await expect(index.locator('td[data-column="git"] .git-ahead')).toHaveAttribute("title", /1 unpushed commit/);
  await index.getByRole("button", { name: "Git status", exact: true }).press("Enter");
  await expect(index.locator('th[data-column="git"]')).toHaveAttribute("aria-sort", "ascending");
  await page.screenshot({ path: join(target, "paths-overview-vibrant.png"), fullPage: true });
  await page.emulateMedia({ colorScheme: "dark" });
  await page.screenshot({ path: join(target, "paths-overview-compact-dark.png"), fullPage: true });
  await page.emulateMedia({ colorScheme: "light" });
  await expect(index.locator('td[data-column="size"]')).toHaveCSS("text-align", "right");
  await expect(index.locator('th[data-column="size"]')).toHaveCSS("text-align", "right");
  await page.getByRole("link", { name: repo, exact: true }).click();
  const summary = page.getByRole("region", { name: "Path Git status", exact: true });
  await expect(summary).toContainText("Current branch: main");
  await expect(summary).toContainText("1 staged");
  await expect(summary).toContainText("1 modified");
  await expect(summary).toContainText("1 untracked");
  await expect(summary).toContainText("0 conflicts");
  await expect(summary.locator(".worktree-status")).toHaveCount(1);
  const table = page.getByRole("table");
  await expect(table.getByRole("button", { name: "Current branch", exact: true })).toHaveCount(0);
  await expect(table.getByRole("button", { name: "Git changes", exact: true })).toHaveCount(0);
  await expect(table.getByRole("button", { name: "Recorded branch", exact: true })).toBeVisible();
  await expect(table.locator("tbody")).toContainText("historical-codex");
  await expect(table.locator("tbody")).toContainText("historical-claude");
  for (const column of ["size", "user", "assistant"]) {
    await expect(table.locator(`td[data-column="${column}"]`).first()).toHaveCSS("text-align", "right");
    await expect(table.locator(`th[data-column="${column}"]`)).toHaveCSS("text-align", "right");
  }
  await page.getByRole("searchbox").fill("historical-codex");
  await expect(table.locator("tbody tr")).toHaveCount(1);
  await expect(summary).toContainText("1 staged");
  await page.screenshot({ path: join(target, "paths-git-summary.png"), fullPage: true });
  await page.emulateMedia({ colorScheme: "dark" });
  await page.screenshot({ path: join(target, "paths-git-summary-dark.png"), fullPage: true });
  await page.emulateMedia({ colorScheme: "light" });
  await page.setViewportSize({ width: 390, height: 844 });
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  execFileSync("git", ["reset", "--hard", "HEAD"], { cwd: repo });
  rmSync(join(repo, "untracked.txt"));
  await page.getByRole("button", { name: "Refresh inventory" }).click();
  await expect(summary).toContainText("Clean worktree");
  await page.getByRole("link", { name: "Paths", exact: true }).click();
  await expect(page.locator('td[data-column="git"] .git-badge')).toHaveText(["clean", "↑1"]);
  execFileSync("git", ["branch", "-f", "upstream-fixture", "HEAD"], { cwd: repo });
  await page.getByRole("button", { name: "Refresh inventory" }).click();
  await expect(page.locator('td[data-column="git"]')).toHaveText("clean");
  await page.getByRole("link", { name: repo, exact: true }).click();
  execFileSync("git", ["checkout", "--detach"], { cwd: repo });
  await page.getByRole("button", { name: "Refresh inventory" }).click();
  await expect(summary).toContainText("Detached HEAD");
  await page.getByRole("link", { name: "Paths", exact: true }).click();
  await expect(page.locator('td[data-column="git"] .git-badge')).toHaveText(["clean", "↑?"]);
  await expect(page.locator('td[data-column="git"] .git-unknown')).toHaveAttribute("title", /no upstream/);
});


test("system theme changes apply to the workspace and loading dialog without reload", async ({ page }) => {
  let release;
  const gate = new Promise(resolve => { release = resolve; });
  await page.route("**/api/{scan,load}", async route => { await gate; await route.continue(); });
  await page.emulateMedia({ colorScheme: "dark" });
  try {
    await page.goto(url);
    await expect(page.locator("html")).toHaveCSS("color-scheme", "dark");
    await expect(page.locator("#busy-dialog")).toBeVisible();
    await expect(page.locator("#busy-dialog")).toHaveCSS("background-color", "rgb(17, 20, 35)");
    release();
    await page.getByRole("link", { name: "Paths", exact: true }).click();
    await expect(page.locator("body")).toHaveCSS("background-color", "rgb(17, 20, 35)");
    await expect(page.getByRole("table")).toHaveCSS("background-color", "rgb(26, 31, 51)");
    await expect(page.getByRole("link", { name: "Paths", exact: true })).toHaveCSS("color", "rgb(255, 255, 255)");
    await page.screenshot({ path: join(target, "paths-dark.png"), fullPage: true });
    await page.emulateMedia({ colorScheme: "light" });
    await expect(page.locator("html")).toHaveCSS("color-scheme", "light");
    await expect(page.locator("body")).toHaveCSS("background-color", "rgb(245, 247, 255)");
    await expect(page.getByRole("table")).toHaveCSS("background-color", "rgb(255, 255, 255)");
  } finally { release(); }
});


test("reload and restart use the saved snapshot until an incremental refresh", async ({ page }) => {
  await page.goto(url);
  await expect(page.locator("#path-table tbody tr")).toHaveCount(2);
  const history = join(scratch, "codex/sessions/2026/01/01/rollout-demo.jsonl");
  writeFileSync(history, "unrecognized changed history\n");
  const scans = [];
  page.on("request", request => { if (new URL(request.url()).pathname === "/api/scan") scans.push(request.url()); });
  await page.reload();
  await expect(page.getByRole("status")).toContainText("Saved inventory");
  await expect(page.locator("#path-table tbody tr")).toHaveCount(2);
  await stop();
  await start();
  await page.goto(url);
  await expect(page.getByRole("status")).toContainText("Saved inventory");
  await expect(page.locator("#path-table tbody tr")).toHaveCount(2);
  expect(scans).toHaveLength(0);
  const refreshed = page.waitForResponse(response => new URL(response.url()).pathname === "/api/scan");
  await page.getByRole("button", { name: "Refresh inventory" }).click();
  const events = (await (await refreshed).text()).trim().split("\n").map(line => JSON.parse(line));
  const complete = events.find(event => event.progress?.phase === "complete").progress;
  expect(complete.files_read).toBe(1);
  expect(complete.files_reused).toBe(1);
  await expect(page.locator("#path-table tbody tr")).toHaveCount(1);
  await expect(page.locator("#warnings")).toBeVisible();
});


test("opening a session loads recent messages without rebuilding inventory", async ({ page }) => {
  const history = join(scratch, "codex/sessions/2026/01/01/rollout-demo.jsonl");
  const original = readFileSync(history, "utf8");
  const messages = Array.from({ length: 25 }, (_, i) => JSON.stringify({
    type: "response_item", timestamp: `2026-01-02T00:00:${String(i).padStart(2, "0")}Z`,
    payload: { type: "message", role: i % 2 ? "assistant" : "user", content: [{ type: "input_text", text: `Preview ${i + 1} <img src=x onerror="window.compromised=true">` }] },
  }));
  writeFileSync(history, original + messages.join("\n") + "\n");
  await page.goto(url);
  await expect(page.locator("#path-table tbody tr")).toHaveCount(2);
  const requests = [];
  page.on("request", request => { if (request.url().includes("/api/")) requests.push(new URL(request.url()).pathname); });
  await page.getByRole("link", { name: "Paths", exact: true }).click();
  await page.getByRole("link", { name: "example-project", exact: true }).click();
  await page.getByRole("link", { name: "Fix the parser", exact: true }).click();
  const preview = page.getByRole("region", { name: "Conversation preview" });
  await expect(preview.locator("li")).toHaveCount(10);
  await expect(preview.locator("li").first()).toContainText("Preview 16");
  await expect(preview.locator("li").last()).toContainText("Preview 25");
  await expect(preview.locator("img")).toHaveCount(0);
  expect(await page.evaluate(() => window.compromised)).toBeUndefined();
  await preview.getByRole("spinbutton", { name: "Recent messages" }).fill("20");
  await preview.getByRole("button", { name: "Show messages" }).click();
  await expect(preview.locator("li")).toHaveCount(20);
  await expect(preview.locator("li").first()).toContainText("Preview 6");
  expect(new URL(page.url()).searchParams.get("messages")).toBe("20");
  expect(requests).toEqual(["/api/conversation", "/api/conversation"]);
  await page.reload();
  await expect(preview.locator("li")).toHaveCount(20);
  await preview.getByRole("spinbutton", { name: "Recent messages" }).fill("101");
  await preview.getByRole("button", { name: "Show messages" }).click();
  await expect(preview.locator(".conversation-status")).toContainText("between 1 and 100");
  await preview.getByRole("spinbutton", { name: "Recent messages" }).fill("5");
  await page.route("**/api/conversation", route => route.fulfill({ status: 409, json: { error: "Conversation unavailable" } }));
  await preview.getByRole("button", { name: "Show messages" }).click();
  await expect(preview.locator(".conversation-status")).toHaveText("Conversation unavailable");
  await expect(preview.getByRole("button", { name: "Show messages" })).toBeEnabled();
  await page.unroute("**/api/conversation");
  await preview.getByRole("button", { name: "Show messages" }).click();
  await expect(preview.locator("li")).toHaveCount(5);
  await page.emulateMedia({ colorScheme: "dark" });
  await page.screenshot({ path: join(target, "conversation-preview-dark.png"), fullPage: true });
  await page.getByRole("link", { name: "Paths", exact: true }).click();
  await page.getByRole("link", { name: "another-project", exact: true }).click();
  await page.getByRole("link", { name: "Review the CLI", exact: true }).click();
  await expect(page.getByRole("region", { name: "Conversation preview" }).locator("li")).toHaveCount(2);
});


test("preview loading stays local and late responses cannot replace another session", async ({ page }) => {
  await page.goto(url);
  await expect(page.locator("#path-table tbody tr")).toHaveCount(2);
  let release;
  const gate = new Promise(resolve => { release = resolve; });
  await page.route("**/api/conversation", async route => {
    if (route.request().postDataJSON().keys[0] !== "codex:codex-demo") return route.continue();
    await gate;
    await route.fulfill({ json: { messages: [{ role: "assistant", text: "Late old session", truncated: false }], warnings: [] } });
  });
  try {
    await page.getByRole("link", { name: "example-project", exact: true }).click();
    await page.getByRole("link", { name: "Fix the parser", exact: true }).click();
    const preview = page.getByRole("region", { name: "Conversation preview" });
    await expect(preview.locator(".conversation-status")).toHaveText("Loading recent messages…");
    await expect(preview.getByRole("button", { name: "Show messages" })).toBeDisabled();
    await expect(page.locator("#busy-dialog")).not.toBeVisible();
    await page.getByRole("link", { name: "Paths", exact: true }).click();
    await page.getByRole("link", { name: "another-project", exact: true }).click();
    await page.getByRole("link", { name: "Review the CLI", exact: true }).click();
    await expect(preview.locator("li")).toHaveCount(2);
    release();
    await expect(preview).not.toContainText("Late old session");
    await expect(preview.locator("li")).toHaveCount(2);
  } finally { release(); }
});


test("app startup fetches one bundled script", async ({ page }) => {
  const scripts = [];
  page.on("request", request => { if (request.resourceType() === "script") scripts.push(new URL(request.url()).pathname); });
  await page.goto(url);
  await expect(page.locator("script[src]")).toHaveCount(1);
  await expect(page.locator("#path-table tbody tr")).toHaveCount(2);
  expect(scripts).toEqual(["/app.js"]);
});


test("session details have their own page with two columns and document scrolling", async ({ page }) => {
  const history = join(scratch, "codex/sessions/2026/01/01/rollout-demo.jsonl");
  const body = readFileSync(history, "utf8");
  const records = Array.from({ length: 25 }, (_, i) => JSON.stringify({ type: "response_item", payload: { type: "message", role: i % 2 ? "assistant" : "user", content: [{ type: "input_text", text: `Message ${i + 1}\n${"Readable conversation text.\n".repeat(6)}` }] } }));
  writeFileSync(history, body + records.join("\n") + "\n");
  await page.goto(url);
  await page.getByRole("link", { name: "Paths", exact: true }).click();
  await page.getByRole("link", { name: "example-project", exact: true }).click();
  await page.getByRole("button", { name: "Session size", exact: true }).click();
  await page.getByRole("link", { name: "Fix the parser", exact: true }).click();
  await expect(page).toHaveURL(/\/session\?/);
  const conversation = page.getByRole("region", { name: "Conversation preview" });
  const metadata = page.getByRole("complementary", { name: "Session details" });
  await expect(conversation.locator("li")).toHaveCount(10);
  await expect(metadata).toContainText("codex: codex-demo");
  await expect(page.getByRole("table")).toHaveCount(0);
  await expect(page.locator("#session-view details")).toHaveCount(0);
  const left = await conversation.boundingBox(), right = await metadata.boundingBox();
  expect(left.x + left.width).toBeLessThanOrEqual(right.x);
  expect(Math.abs(left.y - right.y)).toBeLessThan(3);
  expect(await conversation.locator("ol").evaluate(list => ({ overflow: getComputedStyle(list).overflowY, height: list.clientHeight, content: list.scrollHeight }))).toEqual(expect.objectContaining({ overflow: "visible" }));
  expect(await conversation.locator("ol").evaluate(list => list.scrollHeight <= list.clientHeight + 1)).toBe(true);
  expect(await page.evaluate(() => document.documentElement.scrollHeight > innerHeight * 2)).toBe(true);
  await page.screenshot({ path: join(target, "session-page-desktop.png"), fullPage: true });
  const deep = page.url();
  await page.getByRole("link", { name: "Back to path", exact: true }).click();
  await expect(page.getByRole("table", { name: "Sessions for example-project", exact: true })).toBeVisible();
  expect(new URL(page.url()).searchParams.get("sort")).toBe("size");
  await page.goBack();
  await expect(page).toHaveURL(deep);
  await expect(conversation.locator("li")).toHaveCount(10);
  await page.reload();
  await expect(metadata).toBeVisible();
  await expect(conversation.locator("li")).toHaveCount(10);
  await page.setViewportSize({ width: 390, height: 844 });
  const narrowLeft = await conversation.boundingBox(), narrowRight = await metadata.boundingBox();
  expect(narrowRight.y).toBeGreaterThanOrEqual(narrowLeft.y + narrowLeft.height);
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  await page.screenshot({ path: join(target, "session-page-mobile.png"), fullPage: true });
  const missing = new URL(deep);
  missing.searchParams.set("session", "codex:missing");
  await page.goto(missing.href);
  await expect(page.getByText("This session is no longer available.", { exact: true })).toBeVisible();
  await expect(page.getByRole("link", { name: "Back to path", exact: true })).toBeVisible();
});


test("session details immediately move a session to trash and return to its list", async ({ page }) => {
  await page.goto(url);
  await page.getByRole("link", { name: "Paths", exact: true }).click();
  await page.getByRole("link", { name: "example-project", exact: true }).click();
  await page.getByRole("button", { name: "Session size", exact: true }).click();
  await page.getByRole("link", { name: "Fix the parser", exact: true }).click();
  await expect(page.getByRole("region", { name: "Conversation preview" }).locator("li")).toHaveCount(1);
  const requests = [];
  page.on("request", request => { if (request.url().includes("/api/")) requests.push(new URL(request.url()).pathname); });
  await page.getByRole("button", { name: "Move to Trash", exact: true }).click();
  await expect(page.getByRole("status")).toHaveText("Moved Fix the parser to Trash.");
  expect(new URL(page.url()).pathname).toBe("/paths");
  expect(new URL(page.url()).searchParams.get("path")).toBe("example-project");
  expect(new URL(page.url()).searchParams.get("sort")).toBe("size");
  await expect(page.getByText("No sessions remain at this path.")).toBeVisible();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  expect(requests).toEqual(["/api/trash-session"]);
  expect(existsSync(join(scratch, "codex/sessions/2026/01/01/rollout-demo.jsonl"))).toBe(false);
  await page.getByRole("link", { name: /^Trash / }).click();
  await expect(page.getByRole("link", { name: "Fix the parser", exact: true })).toBeVisible();
  await page.getByRole("checkbox", { name: "Select all trash" }).check();
  await page.getByRole("button", { name: "Restore selected" }).click();
  expect(existsSync(join(scratch, "codex/sessions/2026/01/01/rollout-demo.jsonl"))).toBe(true);
  await page.getByRole("link", { name: "Paths", exact: true }).click();
  await page.getByRole("link", { name: "example-project", exact: true }).click();
  await page.getByRole("link", { name: "Fix the parser", exact: true }).click();
  await expect(page.getByRole("region", { name: "Conversation preview" }).locator("li")).toHaveCount(1);
  await page.getByRole("button", { name: "Move to Trash", exact: true }).click();
  await expect(page.getByRole("status")).toHaveText("Moved Fix the parser to Trash.");
  expect(new URL(page.url()).pathname).toBe("/paths");
  await expect(page.getByRole("link", { name: "Fix the parser", exact: true })).toHaveCount(0);
});


test("path age selection uses last activity, preserves sorting, and moves only selected sessions", async ({ page }) => {
  const now = Date.UTC(2026, 11, 13, 12);
  const day = 86400000;
  const entries = [["old-one", 8], ["old-two", 10], ["boundary", 7], ["recent", 1], ["unknown", null], ["old-three", 70], ["other-path", 90]];
  const directory = join(scratch, "codex/sessions");
  rmSync(directory, { recursive: true });
  mkdirSync(directory);
  writeFileSync(join(scratch, "codex/session_index.jsonl"), entries.map(([id]) => JSON.stringify({ id, thread_name: id })).join("\n") + "\n");
  for (const [id, age] of entries) writeFileSync(join(directory, `${id}.jsonl`), JSON.stringify({ type: "session_meta", ...(age == null ? {} : { timestamp: new Date(now - age * day).toISOString() }), payload: { id, cwd: id === "other-path" ? "another-project" : "example-project" } }) + "\n");
  await page.addInitScript(now => { Date.now = () => now; }, now);
  await page.goto(url);
  await page.getByRole("link", { name: "Paths", exact: true }).click();
  await page.getByRole("link", { name: "example-project", exact: true }).click();
  const table = page.getByRole("table", { name: "Sessions for example-project", exact: true });
  await expect(table.locator("tbody tr")).toHaveCount(6);
  await expect(page.getByRole("button", { name: "Move selected to Trash", exact: true })).toBeDisabled();
  await page.getByRole("button", { name: "Select older than 7 days", exact: true }).click();
  await expect(table.locator('tbody input:checked')).toHaveCount(3);
  await expect(table.getByRole("checkbox", { name: "Select boundary (codex: boundary)", exact: true })).not.toBeChecked();
  await expect(table.getByRole("checkbox", { name: "Select unknown (codex: unknown)", exact: true })).not.toBeChecked();
  await table.getByRole("button", { name: "Session size", exact: true }).click();
  await expect(table.locator('tbody input:checked')).toHaveCount(3);
  await expect(page.locator("#path-selected-count")).toHaveText("3 selected");
  await page.getByRole("searchbox", { name: "Search paths or sessions" }).fill("old-one");
  await expect(page.locator("#path-selected-count")).toHaveText("3 selected (2 hidden by filters)");
  await page.getByRole("button", { name: "Select older than 7 days", exact: true }).click();
  await expect(page.locator("#path-selected-count")).toHaveText("1 selected");
  await page.getByRole("searchbox", { name: "Search paths or sessions" }).fill("");
  await page.getByRole("button", { name: "Select older than 7 days", exact: true }).click();
  const requests = [];
  page.on("request", request => { if (request.url().includes("/api/")) requests.push(new URL(request.url()).pathname); });
  await page.getByRole("button", { name: "Move selected to Trash", exact: true }).click();
  await expect(page.getByRole("status")).toHaveText("3 succeeded; 0 failed.");
  await expect(table.locator("tbody tr")).toHaveCount(3);
  await expect(page.locator("#path-selected-count")).toHaveText("0 selected");
  await expect(page.getByRole("button", { name: "Move selected to Trash", exact: true })).toBeDisabled();
  expect(requests).toEqual(["/api/trash-selected"]);
  for (const [id] of entries) expect(existsSync(join(directory, `${id}.jsonl`))).toBe(!["old-one", "old-two", "old-three"].includes(id));
  await page.getByRole("checkbox", { name: "Select visible", exact: true }).check();
  await expect(table.locator('tbody input:checked')).toHaveCount(3);
  await page.getByRole("button", { name: "Clear selection", exact: true }).click();
  await expect(table.locator('tbody input:checked')).toHaveCount(0);
  await page.screenshot({ path: join(target, "path-bulk-selection.png"), fullPage: true });
});


test("path bulk selection survives errors, blocks incomplete scans, and resets across paths", async ({ page }) => {
  await page.goto(url);
  await page.getByRole("link", { name: "Paths", exact: true }).click();
  await page.getByRole("link", { name: "example-project", exact: true }).click();
  await page.getByRole("checkbox", { name: "Select visible", exact: true }).check();
  await page.route("**/api/trash-selected", route => route.fulfill({ status: 409, json: { error: "Could not move selected sessions" } }));
  await page.getByRole("button", { name: "Move selected to Trash", exact: true }).click();
  await expect(page.getByRole("status")).toHaveText("Could not move selected sessions");
  await expect(page.locator("#path-selected-count")).toHaveText("1 selected");
  await expect(page.getByRole("button", { name: "Move selected to Trash", exact: true })).toBeEnabled();
  const malformed = join(scratch, "claude/projects/malformed.jsonl");
  writeFileSync(malformed, "not a conversation\n");
  await page.getByRole("button", { name: "Refresh inventory" }).click();
  await expect(page.locator("#warnings")).toBeVisible();
  await expect(page.getByRole("button", { name: "Move selected to Trash", exact: true })).toBeDisabled();
  await expect(page.locator("#path-selected-count")).toHaveText("1 selected");
  rmSync(malformed);
  await page.getByRole("button", { name: "Refresh inventory" }).click();
  await expect(page.locator("#warnings")).not.toBeVisible();
  await expect(page.getByRole("button", { name: "Move selected to Trash", exact: true })).toBeEnabled();
  await page.getByRole("link", { name: "All paths", exact: true }).click();
  await page.getByRole("link", { name: "another-project", exact: true }).click();
  await expect(page.locator("#path-selected-count")).toHaveText("0 selected");
  await page.getByRole("link", { name: "All paths", exact: true }).click();
  await page.getByRole("link", { name: "example-project", exact: true }).click();
  await expect(page.locator("#path-selected-count")).toHaveText("0 selected");
  expect(existsSync(join(scratch, "codex/sessions/2026/01/01/rollout-demo.jsonl"))).toBe(true);
});


test("Paths overview selects missing rows before moving and rechecks recreated directories", async ({ page }) => {
  const codex = join(scratch, "codex/sessions/2026/01/01/rollout-demo.jsonl");
  const claudeSource = join(scratch, "claude/projects/example/claude-demo.jsonl");
  const missingA = join(scratch, "missing-a");
  const missingB = join(scratch, "missing-b");
  const available = join(scratch, "available");
  const notDirectory = join(scratch, "ordinary-file");
  mkdirSync(available);
  writeFileSync(notDirectory, "ordinary file");
  const records = readFileSync(codex, "utf8").trim().split("\n").map(line => JSON.parse(line));
  records[0].payload.cwd = missingA;
  writeFileSync(codex, records.map(record => JSON.stringify(record)).join("\n") + "\n");
  for (const [id, cwd] of [["extra-missing", missingA], ["available", available], ["available-two", available], ["unknown", null], ["not-directory", notDirectory]]) {
    writeFileSync(join(scratch, `codex/sessions/${id}.jsonl`), JSON.stringify({ type: "session_meta", payload: { id, ...(cwd ? { cwd } : {}) } }) + "\n");
  }
  const index = join(scratch, "codex/session_index.jsonl");
  writeFileSync(index, readFileSync(index, "utf8") + '{"id":"extra-missing","thread_name":"Extra missing session"}\n');
  const conversation = readFileSync(claudeSource, "utf8").trim().split("\n").map(line => JSON.parse(line));
  for (const record of conversation) if (record.cwd) record.cwd = missingB;
  writeFileSync(claudeSource, conversation.map(record => JSON.stringify(record)).join("\n") + "\n");
  await page.goto(url);
  await page.getByRole("link", { name: "Paths", exact: true }).click();
  const table = page.getByRole("table", { name: "Session paths", exact: true });
  const move = page.getByRole("button", { name: "Move selected to Trash", exact: true });
  const selectMissing = page.getByRole("button", { name: "Select Missing", exact: true });
  await expect(move).toBeDisabled();
  const selectionRequests = [];
  page.on("request", request => { if (request.url().includes("/api/")) selectionRequests.push(new URL(request.url()).pathname); });
  await selectMissing.click();
  await expect(table.locator("tbody input:checked")).toHaveCount(2);
  await expect(page.locator("#paths-selected-count")).toContainText("2 paths selected · 3 sessions to move");
  expect(selectionRequests).toEqual([]);
  expect(existsSync(codex)).toBe(true);
  expect(existsSync(claudeSource)).toBe(true);
  await page.getByRole("combobox", { name: "Agent", exact: true }).selectOption("claude");
  await selectMissing.click();
  await expect(page.locator("#paths-selected-count")).toContainText("1 path selected · 1 session to move");
  await page.getByRole("combobox", { name: "Agent", exact: true }).selectOption("");
  await selectMissing.click();
  await expect(page.locator("#paths-selected-count")).toContainText("2 paths selected · 3 sessions to move");
  mkdirSync(missingA);
  await move.click();
  await expect(page.getByRole("status")).toContainText("no longer missing");
  await expect(move).toBeEnabled();
  expect(existsSync(codex)).toBe(true);
  expect(existsSync(claudeSource)).toBe(true);
  rmSync(missingA, { recursive: true });
  const requests = [];
  page.on("request", request => { if (request.url().includes("/api/")) requests.push(new URL(request.url()).pathname); });
  await move.click();
  await expect(page.getByRole("status")).toHaveText("3 succeeded; 0 failed.");
  await expect(move).toBeDisabled();
  expect(requests).toEqual(["/api/trash-paths"]);
  expect(existsSync(codex)).toBe(false);
  expect(existsSync(claudeSource)).toBe(false);
  for (const id of ["available", "available-two", "unknown", "not-directory"]) expect(existsSync(join(scratch, `codex/sessions/${id}.jsonl`))).toBe(true);
  await page.getByRole("link", { name: /^Trash / }).click();
  await expect(page.locator("#trash-list article")).toHaveCount(3);
  await page.getByRole("link", { name: "Paths", exact: true }).click();
  await table.getByRole("checkbox", { name: "Select visible paths", exact: true }).check();
  await expect(table.locator("tbody input:checked")).toHaveCount(3);
  await expect(page.locator("#paths-selected-count")).toContainText("3 paths selected · 4 sessions to move");
  await move.click();
  await expect(page.getByRole("status")).toHaveText("4 succeeded; 0 failed.");
  expect(existsSync(available)).toBe(true);
  expect(existsSync(notDirectory)).toBe(true);
  expect(existsSync(join(scratch, "codex/sessions/extra-missing.jsonl"))).toBe(false);
});



test("overview path checkboxes reflect filtered providers and partial path selections", async ({ page }) => {
  const claude = join(scratch, "claude/projects/example/claude-demo.jsonl");
  writeFileSync(claude, readFileSync(claude, "utf8").replaceAll("another-project", "example-project"));
  await page.goto(url);
  await expect(page.locator("#path-table tbody tr")).toHaveCount(1);
  await page.getByRole("link", { name: "Paths", exact: true }).click();
  const table = page.getByRole("table", { name: "Session paths", exact: true });
  const row = table.getByRole("checkbox", { name: "Select path example-project", exact: true });
  const all = table.getByRole("checkbox", { name: "Select visible paths", exact: true });
  const requests = [];
  page.on("request", request => { if (request.url().includes("/api/")) requests.push(new URL(request.url()).pathname); });
  await page.getByRole("combobox", { name: "Agent", exact: true }).selectOption("codex");
  await row.check();
  await expect(page.locator("#paths-selected-count")).toContainText("1 path selected · 1 session to move");
  await page.getByRole("combobox", { name: "Agent", exact: true }).selectOption("");
  await expect(row).toHaveJSProperty("indeterminate", true);
  await row.focus();
  await page.keyboard.press("Space");
  await expect(row).toBeChecked();
  await expect(row).toHaveJSProperty("indeterminate", false);
  await expect(all).toBeChecked();
  await expect(page.locator("#paths-selected-count")).toContainText("1 path selected · 2 sessions to move");
  await table.getByRole("button", { name: "Session size", exact: true }).click();
  await expect(row).toBeChecked();
  await all.uncheck();
  await expect(page.locator("#paths-selected-count")).toContainText("0 paths selected · 0 sessions to move");
  await all.check();
  await page.getByRole("searchbox", { name: "Search paths or sessions" }).fill("no matching paths");
  await expect(all).toBeDisabled();
  await expect(page.locator("#paths-selected-count")).toContainText("2 hidden by filters");
  await page.getByRole("button", { name: "Clear selection", exact: true }).click();
  await expect(page.getByRole("button", { name: "Move selected to Trash", exact: true })).toBeDisabled();
  expect(requests).toEqual([]);
});


test("Paths replaces triage and shows total session count and storage", async ({ page }) => {
  const codex = join(scratch, "codex/sessions/2026/01/01/rollout-demo.jsonl");
  const claude = join(scratch, "claude/projects/example/claude-demo.jsonl");
  const bytes = Buffer.byteLength(readFileSync(codex)) + Buffer.byteLength(readFileSync(claude));
  await page.goto(url);
  await expect(page).toHaveURL(/\/paths#/);
  await expect(page.getByRole("link", { name: "Sessions", exact: true })).toHaveCount(0);
  await expect(page.getByRole("button", { name: /Mark for cleanup|Review removal|^Keep$|^Review$/ })).toHaveCount(0);
  await expect(page.locator("#path-count")).toContainText("2 sessions");
  await expect(page.locator("#path-count")).toHaveAttribute("data-total-bytes", String(bytes));
  await expect(page.locator("#message")).toContainText(/2 sessions · [\d.,]+ kB total/);
  await expect(page.locator('td[data-column="git"]')).toHaveText(["—", "—"]);
  await page.getByRole("combobox", { name: "Agent", exact: true }).selectOption("codex");
  await expect(page.locator("#path-count")).toContainText("2 sessions");
  await expect(page.locator("#path-count")).toContainText("1 shown");
  await page.getByRole("link", { name: "example-project", exact: true }).click();
  await expect(page.locator("#path-count")).toContainText("1 session");
  await expect(page.locator("#path-count")).toHaveAttribute("data-total-bytes", String(Buffer.byteLength(readFileSync(codex))));
  await expect(page.getByRole("columnheader", { name: "Decision", exact: true })).toHaveCount(0);
  await page.getByRole("link", { name: "Fix the parser", exact: true }).click();
  await expect(page.getByText("Saved decision", { exact: true })).toHaveCount(0);
  await expect(page.getByRole("textbox", { name: "Personal note" })).toHaveCount(0);
  await page.getByRole("button", { name: "Move to Trash", exact: true }).click();
  await expect(page.getByRole("status")).toHaveText("Moved Fix the parser to Trash.");
  await page.getByRole("link", { name: /^Trash / }).click();
  await page.getByRole("checkbox", { name: "Select all trash" }).check();
  await page.getByRole("button", { name: "Delete permanently", exact: true }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Delete permanently", exact: true }).click();
  await expect(page.getByText("Trash is empty.")).toBeVisible();
});

test("legacy Sessions links redirect to Paths and unknown sizes are explicit", async ({ page, request }) => {
  const [base, token] = url.split("/#");
  const response = await request.get(`${base}/api/view`, { headers: { "X-Sessionary-Token": token } });
  const inventory = await response.json();
  const known = inventory.sessions[1].session.size_bytes;
  inventory.sessions[0].session.size_bytes = null;
  await page.route("**/api/load", route => route.fulfill({ contentType: "application/x-ndjson", body: JSON.stringify({ view: inventory }) + "\n" }));
  const legacy = new URL(url);
  legacy.pathname = "/sessions";
  legacy.search = "?q=parser&decision=keep&group=cleanup";
  await page.goto(legacy.href);
  await expect(page).toHaveURL(/\/paths\?q=parser#/);
  await expect(page.locator("#path-count")).toContainText("2 sessions");
  await expect(page.locator("#path-count")).toContainText("1 unknown size");
  await expect(page.locator("#path-count")).toHaveAttribute("data-total-bytes", String(known));
  legacy.search = "?session=codex%3Acodex-demo";
  await page.goto(legacy.href);
  await expect(page).toHaveURL(/\/session\?/);
  await expect(page.getByRole("complementary", { name: "Session details" })).toContainText("codex: codex-demo");
  await expect(page.getByRole("link", { name: "Back to paths", exact: true })).toBeVisible();
  for (const endpoint of ["mark", "preview", "trash"]) {
    const result = await request.post(`${base}/api/${endpoint}`, { headers: { "X-Sessionary-Token": token, Origin: base }, data: { keys: ["codex:codex-demo"], confirm: true } });
    expect(result.status()).toBe(409);
  }
});
