// node stepup-relay.mjs [minutes] — attaches the virtual key to the Studio tab and, each time a CLI command writes a
// new step-up link to stepups.log, opens it there and brings the window forward. It clicks NOTHING: the maintainer
// presses "Confirm" on each page; the key only answers the ceremony their click starts. Exits on "CONFIG DONE".
import { chromium } from "playwright-core";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
const minutes = Number(process.argv[2] ?? 30);
const LOG = new URL("./stepups.log", import.meta.url);
const CRED = new URL("./credentials.json", import.meta.url);
const browser = await chromium.connectOverCDP("http://127.0.0.1:9333");
const context = browser.contexts()[0];
const page = context.pages().find((p) => p.url().startsWith("http://localhost:8081")) ?? context.pages()[0];
const cdp = await context.newCDPSession(page);
await cdp.send("WebAuthn.enable", { enableUI: false });
const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", {
  options: { protocol: "ctap2", transport: "usb", hasResidentKey: true, hasUserVerification: true,
    isUserVerified: true, automaticPresenceSimulation: true },
});
for (const credential of existsSync(CRED) ? JSON.parse(readFileSync(CRED, "utf8")) : []) {
  await cdp.send("WebAuthn.addCredential", { authenticatorId, credential });
}
console.log("relay ready");
const seen = new Set();
const end = Date.now() + minutes * 60000;
while (Date.now() < end) {
  const log = existsSync(LOG) ? readFileSync(LOG, "utf8") : "";
  for (const m of log.matchAll(/Open (https:\/\/localhost:8080\/stepup\?request=[\w-]+)/g)) {
    if (seen.has(m[1])) continue;
    seen.add(m[1]);
    await page.goto(m[1], { waitUntil: "load" }).catch((e) => console.log("open failed:", e.message.split("\n")[0]));
    await page.bringToFront();
    const text = await page.evaluate(() => document.body.innerText).catch(() => "");
    console.log(new Date().toISOString(), `opened step-up ${seen.size}:`, text.replace(/\s+/g, " ").slice(0, 160));
  }
  if (/CONFIG DONE/.test(log) && log.trim().endsWith("failed")) break;
  await new Promise((r) => setTimeout(r, 1500));
}
const { credentials } = await cdp.send("WebAuthn.getCredentials", { authenticatorId });
if (credentials.length > 0) writeFileSync(CRED, JSON.stringify(credentials), { mode: 0o600 });
await browser.close();
console.log("relay stopped");
