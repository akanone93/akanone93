// Guide §5: approve a `plux login` code that this session started itself, in Studio (device authorization):
// organisation Apply Register, the "I started this sign-in myself" box, Approve, with the virtual key's step-up.
export default async (s, [url, orgName = "Apply Register"]) => {
  const p = s.page;
  await p.goto(url, { waitUntil: "load" });
  await p.waitForTimeout(2500);
  const main = p.locator("main");
  const code = await main.getByLabel("Code from your terminal").inputValue().catch(() => "?");
  await main.getByLabel("Organisation", { exact: true }).click();
  await p.waitForTimeout(500);
  await p.getByRole("option", { name: orgName }).first().click();
  await p.waitForTimeout(500);
  await main.getByRole("checkbox").first().check();
  await main.getByRole("button", { name: "Approve" }).click();
  await s.stepUp(2500);
  await p.waitForTimeout(2000);
  return { code, after: (await main.innerText()).slice(0, 400) };
};
