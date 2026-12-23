// Guide §4.2: Administration › Environments and secrets: AR_GATEWAY_KEY in each environment.
// The value is random per environment (ar-api does not check it); it is never printed.
import { randomBytes } from "node:crypto";
import ids from "../ids.json" with { type: "json" };

export default async (s) => {
  const p = s.page;
  await p.goto(`http://localhost:8081/o/${ids.org}/admin/environments`, { waitUntil: "load" });
  await p.waitForTimeout(2500);
  const out = [];
  for (const env of ["development", "staging", "production"]) {
    const row = p.getByRole("row").filter({ has: p.getByRole("cell", { name: env, exact: true }) });
    const show = row.getByRole("button", { name: "Show secrets" });
    if (await show.count()) {
      await show.click();
      await p.waitForTimeout(1500);
    }
    const section = p.locator("main");
    if (await section.getByRole("cell", { name: "AR_GATEWAY_KEY", exact: true }).count()) {
      out.push({ env, already: true });
      continue;
    }
    await section.getByLabel("Key", { exact: true }).fill("AR_GATEWAY_KEY");
    await section.getByLabel("Value", { exact: true }).fill(randomBytes(24).toString("base64url"));
    await section.getByRole("button", { name: "Set secret" }).click();
    const steppedUp = await s.stepUp(2500);
    await p.waitForTimeout(1500);
    out.push({ env, steppedUp, listed: await section.getByRole("cell", { name: "AR_GATEWAY_KEY", exact: true }).count() });
  }
  return out;
};
