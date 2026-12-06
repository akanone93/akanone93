// node hold-key.mjs [minutes] [url] — opens url (if given) and attaches the virtual key to the Studio tab and clicks NOTHING: the maintainer
// presses the buttons; the key only answers a WebAuthn ceremony they start. Exits when the CLI approval page
// is gone (approved or denied) or after the given minutes.
import { chromium } from "playwright-core";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
const minutes = Number(process.argv[2] ?? 10);
const url = process.argv[3];
const CRED = new URL("./credentials.json", import.meta.url);
const browser = await chromium.connectOverCDP("http://127.0.0.1:9222");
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
if (url) { await page.goto(url, { waitUntil: "load" }); await page.waitForTimeout(3000); }
await page.bringToFront();
const first = await page.evaluate(() => document.body.innerText).catch(() => "");
console.log("key attached at", page.url());
console.log(first.slice(0, 700));
console.log("--- waiting for the maintainer");
const end = Date.now() + minutes * 60000;
let last = "";
while (Date.now() < end) {
  const text = await page.evaluate(() => document.body.innerText).catch(() => "");
  const state = text === first ? "waiting" : "changed";
  if (state !== last) { console.log(new Date().toISOString(), state); last = state; }
  if (state === "changed") { console.log(text.slice(0, 600)); break; }
  await new Promise((r) => setTimeout(r, 2000));
}
const { credentials } = await cdp.send("WebAuthn.getCredentials", { authenticatorId });
if (credentials.length > 0) writeFileSync(CRED, JSON.stringify(credentials), { mode: 0o600 });
await browser.close();
