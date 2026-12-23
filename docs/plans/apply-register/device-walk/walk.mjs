// node walk.mjs <plugin|all|params> [language] [fromRoute] — for each page route: Studio console › Device › Screen
// route, Parameters (from route-params.json) and Language, then Apply; waits until the phone's screen settles, then
// keeps the phone's screenshot and visible labels (adb) and the device errors Studio's console received since the
// last page. `params` walks only the routes that declare parameters.
// Privacy: a screenshot is taken only while the Plux Dev app is the focused window, so a call screen, a notification
// shade or another app is never captured; Do Not Disturb is switched on for the walk and restored afterwards.
// Presses no confirmation. Writes walk/<lang>/<route>.png|.json and walk/<lang>/summary.json.
import { chromium } from "playwright-core";
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync, mkdirSync } from "node:fs";

const [which = "all", lang = "", from = ""] = process.argv.slice(2);
const DEV_APP = "dev.plux.dev";
const params = (() => {
  try {
    return JSON.parse(readFileSync("route-params.json", "utf8"));
  } catch {
    return {};
  }
})();
let routes = JSON.parse(readFileSync("routes.json", "utf8")).filter(
  (r) =>
    typeof r.route === "string" &&
    (which === "all" || (which === "params" ? r.params.length > 0 : r.plugin === which)),
);
if (from) routes = routes.slice(Math.max(0, routes.findIndex((r) => r.route === from)));
const dir = `walk/${lang || "default"}`;
mkdirSync(dir, { recursive: true });
const adb = (...a) =>
  execFileSync("adb", ["-s", process.env.ANDROID_SERIAL ?? "RFCX20TNHNT", ...a], {
    maxBuffer: 64 << 20,
    env: { ...process.env, MSYS_NO_PATHCONV: "1" },
  });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const dump = () => {
  adb("shell", "uiautomator", "dump", "/sdcard/ui.xml");
  return adb("exec-out", "cat", "/sdcard/ui.xml").toString("utf8");
};
const labelsOf = (xml) =>
  [...xml.matchAll(/(?:text|content-desc)="([^"]+)"/g)]
    .map((m) => m[1])
    .filter((v, i, a) => a.indexOf(v) === i)
    .slice(0, 60);
const devAppInFront = () =>
  (adb("shell", "dumpsys", "window").toString("utf8").match(/mCurrentFocus=.*/)?.[0] ?? "").includes(DEV_APP);

const zenBefore = adb("shell", "settings", "get", "global", "zen_mode").toString().trim();
adb("shell", "cmd", "notification", "set_dnd", "priority");

const browser = await chromium.connectOverCDP(process.env.DRIVER_CDP ?? "http://127.0.0.1:9333");
const p = browser.contexts()[0].pages().find((x) => x.url().includes("/plugins/"));
const panel = () => p.locator("div", { has: p.getByRole("button", { name: "Reload screen" }) }).last();
if (!(await p.getByRole("button", { name: "Reload screen" }).isVisible().catch(() => false))) {
  if (!(await p.getByText("Process flow", { exact: true }).isVisible().catch(() => false))) {
    await p.getByRole("button", { name: /developer console/i }).first().click();
    await p.waitForTimeout(1200);
  }
  await p.getByRole("tab", { name: "Device", exact: true }).click();
  await p.waitForTimeout(800);
}
const logLines = async () => {
  await p.getByRole("tab", { name: /^Logs/ }).click();
  await p.waitForTimeout(400);
  const t = await p.locator("body").innerText();
  await p.getByRole("tab", { name: "Device", exact: true }).click();
  await p.waitForTimeout(300);
  const lines = t.split("\n");
  const out = [];
  for (let i = 0; i < lines.length; i++)
    if (/^\d\d:\d\d:\d\d\.\d{3}$/.test(lines[i]) && /PLX-|ERROR/.test(lines[i + 1] || ""))
      out.push(`${lines[i]} ${lines[i + 1]} ${(lines[i + 2] || "").startsWith("runtime") ? lines[i + 2] : ""}`.trim());
  return out;
};
let seen = new Set(await logLines());
const summary = [];
let previous = labelsOf(dump()).join("\n");
try {
  for (const r of routes) {
    // The phone's screen must stay on: wake it and drop a lock screen with no credential.
    adb("shell", "input", "keyevent", "KEYCODE_WAKEUP");
    adb("shell", "wm", "dismiss-keyguard");
    for (let i = 0; i < 20 && !dump().includes("Connection: Live"); i++) await sleep(1500);
    const given = params[r.route];
    await panel().getByLabel("Screen route", { exact: true }).fill(r.route);
    await panel().getByLabel("Parameters", { exact: true }).fill(given ? JSON.stringify(given) : "");
    await panel().getByLabel("Language", { exact: true }).fill(lang);
    await p.getByRole("button", { name: "Apply", exact: true }).click();
    // Settled: the labels changed from the last page's (or 6 s passed) and two reads 800 ms apart agree.
    let labels = [];
    const start = Date.now();
    for (let last = ""; Date.now() - start < 15000; ) {
      await sleep(800);
      const now = labelsOf(dump()).join("\n");
      if (now === last && (now !== previous || Date.now() - start > 6000)) break;
      last = now;
    }
    labels = labelsOf(dump());
    previous = labels.join("\n");
    let shot = "skipped: the Dev app was not in front";
    if (devAppInFront()) {
      writeFileSync(`${dir}/${r.route}.png`, adb("exec-out", "screencap", "-p"));
      shot = `${r.route}.png`;
    }
    const now = await logLines();
    const errors = now.filter((l) => !seen.has(l));
    seen = new Set(now);
    const rec = { ...r, given: given ?? null, shot, labels, errors };
    writeFileSync(`${dir}/${r.route}.json`, JSON.stringify(rec, null, 1));
    summary.push({ route: r.route, kind: r.kind, params: r.params, given: given ?? null, shot, labelCount: labels.length, firstLabels: labels.slice(0, 8), errors });
    console.log(
      `${r.route}: ${labels.length} labels, ${errors.length} new errors${shot.startsWith("skipped") ? " (no shot)" : ""}${errors.length ? " — " + errors.slice(0, 2).join(" | ").slice(0, 200) : ""}`,
    );
  }
} finally {
  writeFileSync(`${dir}/summary.json`, JSON.stringify(summary, null, 1));
  // Do Not Disturb back as it was: off unless it was on before the walk.
  if (zenBefore === "0" || zenBefore === "null") adb("shell", "cmd", "notification", "set_dnd", "off");
  await browser.close();
}
