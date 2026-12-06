// Guide §3.3: Administration › Teams: platform (Platform), orgs (Orgs), qa (QA).
const ORG = "01a2478a-6a15-7294-a680-f151bed2e9d4";
export default async (s) => {
  const p = s.page;
  await p.goto(`http://localhost:8081/o/${ORG}/admin/teams`, { waitUntil: "load" });
  await p.waitForTimeout(2000);
  const done = [];
  for (const [key, name] of [["platform", "Platform"], ["orgs", "Orgs"], ["qa", "QA"]]) {
    if (await p.getByRole("cell", { name: key, exact: true }).count()) continue;
    await p.getByLabel("Key", { exact: true }).fill(key);
    await p.getByLabel("Name", { exact: true }).fill(name);
    await p.getByRole("button", { name: "Create team" }).click();
    done.push({ key, steppedUp: await s.stepUp() });
    await p.waitForTimeout(1500);
  }
  return { done, cells: await p.getByRole("cell").allInnerTexts() };
};
