// Guide §3.2: New organisation (organisation menu): name Apply Register, key apply-register.
export default async (s) => {
  const p = s.page;
  await p.goto("http://localhost:8081/", { waitUntil: "load" });
  await p.waitForTimeout(2000);
  await p.getByText("Plux Studio", { exact: true }).first().click();
  await p.waitForTimeout(800);
  const menu = await p.getByRole("menuitem").allInnerTexts();
  if (menu.some((t) => /apply register/i.test(t))) return { already: true, menu };
  await p.getByRole("menuitem", { name: /new organi[sz]ation/i }).first().click();
  await p.waitForTimeout(1200);
  const dlg = p.getByRole("dialog");
  await dlg.getByLabel("Name").fill("Apply Register");
  await dlg.getByLabel("Key").fill("apply-register");
  const buttons = await dlg.getByRole("button").allInnerTexts();
  await dlg.getByRole("button", { name: /create|add|save/i }).last().click();
  await p.waitForTimeout(4000);
  return { buttons, url: p.url() };
};
