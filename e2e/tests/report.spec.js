import { test, expect } from "@playwright/test";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, cpSync, readFileSync, writeFileSync, mkdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { resolve, join } from "node:path";
import { pathToFileURL } from "node:url";

const root = resolve(import.meta.dirname, "../..");
const fixtures = join(root, "crates/sessionary/tests/fixtures");
const target = process.env.CARGO_TARGET_DIR ? resolve(root, process.env.CARGO_TARGET_DIR) : join(root, "target");
const binary = join(target, "debug", process.platform === "win32" ? "sessionary.exe" : "sessionary");
let scratch;

test.beforeAll(() => {
  test.setTimeout(120000);
  execFileSync("cargo", ["build", "-p", "sessionary"], { cwd: root });
  scratch = mkdtempSync(join(tmpdir(), "sessionary-browser-"));
});
test.afterAll(() => { if (scratch) rmSync(scratch, { recursive: true, force: true }); });

function report(name, extra = [], codex = join(fixtures, "codex")) {
  const file = join(scratch, `${name}.html`);
  execFileSync(binary, ["--codex-home", codex, "--claude-home", join(fixtures, "claude"), ...extra, "report", "--output", file], { cwd: root });
  return pathToFileURL(file).href;
}

test("offline report searches, filters, sorts by keyboard and handles empty results", async ({ page }) => {
  const requests = [];
  page.on("request", request => { if (/^https?:/.test(request.url())) requests.push(request.url()); });
  await page.goto(report("inventory", ["--no-git"]));
  await expect(page.getByRole("heading", { name: "Sessionary" })).toBeVisible();
  await expect(page.getByRole("status")).toHaveText("2 of 2 sessions");
  await expect(page.locator("tbody tr:visible").first()).toContainText("Review the CLI");
  await page.getByRole("button", { name: "Session", exact: true }).focus();
  await page.keyboard.press("Enter");
  await expect(page.locator("tbody tr:visible").first()).toContainText("Fix the parser");
  await expect(page.locator("th[aria-sort=ascending]")).toContainText("Session");
  await page.getByRole("searchbox").fill("parser");
  await expect(page.getByRole("status")).toHaveText("1 of 2 sessions");
  const command = page.getByRole("textbox", { name: "Resume command for Fix the parser" });
  await command.focus();
  expect(await command.evaluate(input => input.selectionEnd - input.selectionStart)).toBe("codex resume codex-demo".length);
  await page.getByRole("searchbox").fill("");
  await page.getByRole("combobox", { name: "Agent" }).selectOption("claude");
  await expect(page.locator("tbody tr:visible")).toHaveCount(1);
  await expect(page.locator("tbody tr:visible")).toContainText("Review the CLI");
  await page.getByRole("searchbox").fill("missing-session");
  await expect(page.getByText("No sessions match these filters.")).toBeVisible();
  expect(requests).toEqual([]);
});

test("metadata is inert text and malformed records show partial-scan diagnostics", async ({ page }) => {
  const home = join(scratch, "hostile-codex");
  cpSync(join(fixtures, "codex"), home, { recursive: true });
  writeFileSync(join(home, "session_index.jsonl"), JSON.stringify({ id: "codex-demo", thread_name: '</script><img src=x onerror="window.compromised=true">' }) + "\n");
  await page.goto(report("escaped", ["--no-git"], home));
  await expect(page.locator("tbody")).toContainText("</script><img");
  await expect(page.locator("img")).toHaveCount(0);
  expect(await page.evaluate(() => window.compromised)).toBeUndefined();
  const result = spawnSync(binary, ["--codex-home", join(fixtures, "broken"), "--claude-home", join(fixtures, "claude"), "--no-git", "report", "--output", "-"], { cwd: root });
  expect(result.status).toBe(2);
  const partial = join(scratch, "partial.html");
  writeFileSync(partial, result.stdout);
  await page.goto(pathToFileURL(partial).href);
  await expect(page.getByText("Incomplete scan — some records could not be read")).toBeVisible();
  await expect(page.locator("tbody tr")).toContainText("Review the CLI");
});

test("session details sort numerically and provider badges have distinct colors", async ({ page }) => {
  await page.goto(report("details", ["--no-git"]));
  const codex = page.locator('tbody tr[data-provider="codex"]');
  const claude = page.locator('tbody tr[data-provider="claude"]');
  await expect(codex.locator('[data-key="size"]')).toContainText("316 B");
  await expect(codex.locator('[data-key="created"] time')).toHaveAttribute("datetime", "2026-01-01T10:00:00.000Z");
  await expect(codex.locator('[data-key="messages"]')).toContainText("1 user · 0 assistant");
  await expect(codex.locator('[data-key="repo"]')).toContainText("Missing working directory");
  const colors = await page.locator("tbody .badge").evaluateAll(badges => badges.map(badge => getComputedStyle(badge).backgroundColor));
  expect(new Set(colors).size).toBe(2);
  await page.getByRole("button", { name: "Messages", exact: true }).click();
  await expect(page.locator("tbody tr").first()).toContainText("Fix the parser");
  await page.getByRole("button", { name: "Created", exact: true }).click();
  await expect(page.locator("tbody tr").first()).toContainText("Fix the parser");
  await page.getByRole("button", { name: "Session size", exact: true }).click();
  await expect(page.locator("tbody tr").first()).toContainText("Fix the parser");
  await page.getByRole("button", { name: "Session size", exact: true }).click();
  await expect(page.locator("tbody tr").first()).toContainText("Review the CLI");
  await expect(claude.locator('[data-key="messages"]')).toContainText("1 user · 1 assistant");
});

test("shows actual staged, modified and untracked files with the current branch", async ({ page }) => {
  const repo = join(scratch, "worktree");
  mkdirSync(repo);
  execFileSync("git", ["init", "-b", "main"], { cwd: repo });
  writeFileSync(join(repo, "tracked.txt"), "staged");
  execFileSync("git", ["add", "--", "tracked.txt"], { cwd: repo });
  writeFileSync(join(repo, "tracked.txt"), "modified");
  writeFileSync(join(repo, "new.txt"), "untracked");
  const home = join(scratch, "git-codex");
  cpSync(join(fixtures, "codex"), home, { recursive: true });
  const transcript = join(home, "sessions/2026/01/01/rollout-demo.jsonl");
  const records = readFileSync(transcript, "utf8").trim().split("\n").map(line => JSON.parse(line));
  records[0].payload.cwd = repo;
  writeFileSync(transcript, records.map(record => JSON.stringify(record)).join("\n") + "\n");
  await page.goto(report("git", ["--provider", "codex"], home));
  await expect(page.locator("tbody tr")).toContainText("1 staged · 1 modified");
  await expect(page.locator("tbody tr")).toContainText("1 untracked · 0 conflicts");
  await expect(page.locator('[data-key="branch"]')).toContainText("main");
  await page.getByRole("checkbox", { name: "Has uncommitted changes" }).check();
  await expect(page.getByRole("status")).toHaveText("1 of 1 sessions");
});

test("offline report follows the system light and dark theme", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "dark" });
  await page.goto(report("system-theme", ["--no-git"]));
  await expect(page.locator("html")).toHaveCSS("color-scheme", "dark");
  await expect(page.locator("table")).toHaveCSS("background-color", "rgba(0, 0, 0, 0)");
  await expect(page.locator(".table-scroll")).toHaveCSS("background-color", "rgb(28, 38, 33)");
  await page.emulateMedia({ colorScheme: "light" });
  await expect(page.locator("html")).toHaveCSS("color-scheme", "light");
  await expect(page.locator(".table-scroll")).toHaveCSS("background-color", "rgb(255, 255, 255)");
});
