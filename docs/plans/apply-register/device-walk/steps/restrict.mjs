// Guide §3.5: Restrictions: team Orgs; release.publish, release.promote; app Apply Register;
// environment production; reason "Designers may not publish to production".
import ids from "../ids.json" with { type: "json" };
const pick = async (p, main, label, name) => {
  await main.getByLabel(label, { exact: true }).click();
  await p.waitForTimeout(600);
  const opts = await p.getByRole("option").allInnerTexts();
  const o = p.getByRole("option", { name });
  if (!(await o.count())) {
    await p.keyboard.press("Escape");
    throw new Error(`${label}: no option ${name} in ${JSON.stringify(opts)}`);
  }
  await o.first().click();
  await p.waitForTimeout(600);
  return opts;
};
export default async (s) => {
  const p = s.page;
  await p.goto(`http://localhost:8081/o/${ids.org}/admin/restrictions`, { waitUntil: "load" });
  await p.waitForTimeout(3000);
  const main = p.locator("main");
  if (await main.getByText("Designers may not publish to production").count()) return "already there";
  const appliesTo = await pick(p, main, "Applies to", /Orgs/);
  await main.getByLabel("Permission patterns (comma-separated)").fill("release.publish, release.promote");
  await main.getByLabel("Reason", { exact: true }).fill("Designers may not publish to production");
  const apps = await pick(p, main, "In app", /Apply Register/);
  const envs = await pick(p, main, "In environment", /production/i);
  await main.getByRole("button", { name: "Add restriction" }).click();
  await s.stepUp(2500);
  await p.waitForTimeout(1500);
  return { appliesTo, apps, envs, table: (await main.locator("table").first().innerText().catch(() => "")).slice(0, 600) };
};
