// node walk.mjs <plugin|all> [language] — for each page route: Studio console › Device › Screen route + Apply,
// then the phone's screenshot and visible labels (adb) and the device errors Studio's console received since the last page.
// Presses no confirmation. Writes walk/<lang>/<route>.png|.json and walk/<lang>/summary.json.
import { chromium } from "playwright-core";
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync, mkdirSync } from "node:fs";
const [which = "all", lang = "", from = ""] = process.argv.slice(2);
let routes = JSON.parse(readFileSync("routes.json", "utf8")).filter((r) => typeof r.route === "string" && (which === "all" || r.plugin === which));
if (from) routes = routes.slice(Math.max(0, routes.findIndex((r) => r.route === from)));
const dir = `walk/${lang || "default"}`; mkdirSync(dir, { recursive: true });
const adb = (...a) => execFileSync("adb", ["-s", "RFCX20TNHNT", ...a], { maxBuffer: 64 << 20, env: { ...process.env, MSYS_NO_PATHCONV: "1" } });
const browser = await chromium.connectOverCDP("http://127.0.0.1:9222");
const p = browser.contexts()[0].pages().find((x) => x.url().includes("/plugins/"));
const panel = () => p.locator("div", { has: p.getByRole("button", { name: "Reload screen" }) }).last();
if (!(await p.getByRole("button", { name: "Reload screen" }).isVisible().catch(() => false))) {
  if (!(await p.getByText("Process flow", { exact: true }).isVisible().catch(() => false))) {
    await p.getByRole("button", { name: /developer console/i }).first().click(); await p.waitForTimeout(1200);
  }
  await p.getByRole("tab", { name: "Device", exact: true }).click(); await p.waitForTimeout(800);
}
const logLines = async () => {
  await p.getByRole("tab", { name: /^Logs/ }).click(); await p.waitForTimeout(400);
  const t = await p.locator("body").innerText();
  await p.getByRole("tab", { name: "Device", exact: true }).click(); await p.waitForTimeout(300);
  const lines = t.split("\n"); const out = [];
  for (let i = 0; i < lines.length; i++) if (/^\d\d:\d\d:\d\d\.\d{3}$/.test(lines[i]) && /PLX-|ERROR/.test(lines[i + 1] || "")) out.push(`${lines[i]} ${lines[i + 1]} ${(lines[i + 2] || "").startsWith("runtime") ? lines[i + 2] : ""}`.trim());
  return out;
};
let seen = new Set(await logLines());
const summary = [];
const live = () => adb("shell", "uiautomator", "dump", "/sdcard/ui.xml") && adb("exec-out", "cat", "/sdcard/ui.xml").toString("utf8").includes("Connection: Live");
const params = (() => { try { return JSON.parse(readFileSync("route-params.json", "utf8")); } catch { return {}; } })();
for (const r of routes) {
  // The phone's screen must stay on: wake it and drop a lock screen with no credential.
  adb("shell", "input", "keyevent", "KEYCODE_WAKEUP"); adb("shell", "wm", "dismiss-keyguard");
  for (let i = 0; i < 20 && !live(); i++) await p.waitForTimeout(1500);
  await panel().getByLabel("Screen route", { exact: true }).fill(r.route);
  await panel().getByLabel("Language", { exact: true }).fill(lang);
  await p.getByRole("button", { name: "Apply", exact: true }).click();
  await p.waitForTimeout(3500);
  writeFileSync(`${dir}/${r.route}.png`, adb("exec-out", "screencap", "-p"));
  adb("shell", "uiautomator", "dump", "/sdcard/ui.xml");
  const xml = adb("exec-out", "cat", "/sdcard/ui.xml").toString("utf8");
  const labels = [...xml.matchAll(/(?:text|content-desc)="([^"]+)"/g)].map((m) => m[1]).filter((v, i, a) => a.indexOf(v) === i).slice(0, 60);
  const now = await logLines();
  const errors = now.filter((l) => !seen.has(l)); seen = new Set(now);
  const rec = { ...r, labels, errors };
  writeFileSync(`${dir}/${r.route}.json`, JSON.stringify(rec, null, 1));
  summary.push({ route: r.route, kind: r.kind, params: r.params, labelCount: labels.length, firstLabels: labels.slice(0, 8), errors });
  console.log(`${r.route}: ${labels.length} labels, ${errors.length} new errors${errors.length ? " — " + errors.slice(0, 2).join(" | ").slice(0, 200) : ""}`);
}
writeFileSync(`${dir}/summary.json`, JSON.stringify(summary, null, 1));
await browser.close();
