// Local-only driver for the Apply Register walk on the dev stack (not part of the repository).
// Attaches to the throwaway Chrome profile started with --remote-debugging-port=9333 (DRIVER_CDP overrides; another
// local app holds 9222 on this machine) and gives
// the page a virtual security key (the WebAuthn method of docs/manual-checks/layer-2-functional/
// security.md), so Studio's "Confirm it's you" and file inputs can be driven while the maintainer
// is away. The key's credential is kept in credentials.json beside this file, so later runs reuse
// the same registered key. Nothing here prints a password or a credential.
import { chromium } from "playwright-core";
import { existsSync, readFileSync, writeFileSync } from "node:fs";

export const STUDIO = "http://localhost:8081";
const CRED = new URL("./credentials.json", import.meta.url);
const SHOTS = "C:/Users/Alpha/AppData/Local/Temp/claude/s/509960027295/scratchpad/shots";

export async function open() {
  const browser = await chromium.connectOverCDP(process.env.DRIVER_CDP ?? "http://127.0.0.1:9333");
  const context = browser.contexts()[0];
  const page =
    context.pages().find((p) => p.url().startsWith(STUDIO)) ?? context.pages()[0] ?? (await context.newPage());
  const cdp = await context.newCDPSession(page);
  await cdp.send("WebAuthn.enable", { enableUI: false });
  const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", {
    options: {
      protocol: "ctap2",
      transport: "usb",
      hasResidentKey: true,
      hasUserVerification: true,
      isUserVerified: true,
      automaticPresenceSimulation: true,
    },
  });
  if (existsSync(CRED)) {
    for (const credential of JSON.parse(readFileSync(CRED, "utf8"))) {
      await cdp.send("WebAuthn.addCredential", { authenticatorId, credential });
    }
  }
  const save = async () => {
    const { credentials } = await cdp.send("WebAuthn.getCredentials", { authenticatorId });
    if (credentials.length > 0) writeFileSync(CRED, JSON.stringify(credentials), { mode: 0o600 });
    return credentials.length;
  };
  // Studio's step-up ("Confirm it is you"): press its button; the virtual key answers the ceremony.
  const confirmDialog = page.getByRole("dialog").filter({ hasText: /Confirm it is you/i });
  const pressConfirm = async () => {
    // Short and tolerant: the locator handler may already have pressed it.
    await confirmDialog
      .getByRole("button", { name: /use security key or passkey/i })
      .click({ timeout: 5000 })
      .catch(() => {});
    await confirmDialog.waitFor({ state: "hidden", timeout: 20000 }).catch(() => {});
  };
  // DRIVER_MANUAL=1: the key is attached but no confirmation is pressed for anyone; the maintainer presses it.
  const manual = process.env.DRIVER_MANUAL === "1";
  if (!manual) await page.addLocatorHandler(confirmDialog, pressConfirm);
  // The inline form some pages show instead (PLX-6201): "Confirm it's you … Confirm with passkey".
  const inlineConfirm = page.getByRole("button", { name: "Confirm with passkey" });
  const pressInline = async () => {
    await inlineConfirm.first().click({ timeout: 5000 }).catch(() => {});
    await inlineConfirm.first().waitFor({ state: "hidden", timeout: 20000 }).catch(() => {});
  };
  if (!manual) await page.addLocatorHandler(inlineConfirm.first(), pressInline);
  // In manual mode stepUp waits (up to 10 minutes) for the maintainer to answer a confirmation that is showing.
  const stepUp = async (wait = 2500) => {
    await page.waitForTimeout(wait);
    if (manual) {
      const showing = async () =>
        (await confirmDialog.isVisible().catch(() => false)) || (await inlineConfirm.first().isVisible().catch(() => false));
      if (!(await showing())) return false;
      console.log("WAITING: a security-key confirmation is showing for the maintainer");
      const end = Date.now() + 600000;
      while (Date.now() < end && (await showing())) await page.waitForTimeout(1500);
      return true;
    }
    let did = false;
    if (await confirmDialog.isVisible().catch(() => false)) {
      await pressConfirm();
      did = true;
    }
    if (await inlineConfirm.first().isVisible().catch(() => false)) {
      await pressInline();
      did = true;
    }
    if (did) await page.waitForTimeout(2000);
    return did;
  };
  const shot = async (name) => {
    const path = `${SHOTS}/${name}.png`;
    await page.screenshot({ path, fullPage: false });
    return path;
  };
  const done = async () => {
    await save();
    await browser.close(); // disconnects; the Chrome instance and its default context stay
  };
  return { browser, context, page, cdp, authenticatorId, save, shot, done, stepUp };
}

/** Reads one KEY=value from deploy/compose/.secrets/dev.env without printing it. */
export function devEnv(key) {
  const text = readFileSync("D:/personal/go/claude/plux3_cld/plux3/deploy/compose/.secrets/dev.env", "utf8");
  const line = text.split(/\r?\n/).find((l) => l.startsWith(`${key}=`));
  if (!line) throw new Error(`${key} is not in dev.env`);
  return line.slice(key.length + 1).replace(/^['"]|['"]$/g, "");
}
