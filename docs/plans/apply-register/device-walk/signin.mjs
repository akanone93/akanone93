// node signin.mjs — signs in to Studio as the seeded dev@plux.localhost (password read from dev.env, never printed).
import { devEnv, open, STUDIO } from "./lib.mjs";

const s = await open();
try {
  await s.page.goto(`${STUDIO}/signin`, { waitUntil: "load" });
  if (s.page.url().includes("/signin")) {
    await s.page.getByLabel("Email").fill("dev@plux.localhost");
    await s.page.getByRole("textbox", { name: "Password" }).fill(devEnv("PLUX_DEV_PASSWORD"));
    await s.page.getByRole("button", { name: "Sign in", exact: true }).click();
    // The second factor: the virtual key registered in §3.1 answers "Use a passkey".
    const passkey = s.page.getByRole("button", { name: /use a passkey/i });
    await passkey.waitFor({ timeout: 8000 }).catch(() => {});
    if (await passkey.isVisible().catch(() => false)) await passkey.click();
    await s.page.waitForURL((u) => !u.pathname.startsWith("/signin"), { timeout: 30000 }).catch(() => {});
    await s.page.waitForLoadState("load");
  }
  await s.page.waitForTimeout(1500);
  console.log("URL:", s.page.url());
  console.log("SHOT:", await s.shot("after-signin"));
  console.log((await s.page.locator("body").innerText()).slice(0, 2500));
} finally {
  await s.done();
}
