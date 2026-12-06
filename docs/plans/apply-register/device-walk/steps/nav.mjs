// node run.mjs steps/nav.mjs "<sidebar item>" ["<sub item>"] — clicks through the sidebar and lists the page's controls.
export default async (s, [item, sub]) => {
  const p = s.page;
  const nav = p.locator("[data-sidebar='sidebar'], nav, aside").first();
  await nav.getByText(item, { exact: true }).first().click();
  await p.waitForTimeout(1200);
  if (sub) {
    await p.getByText(sub, { exact: true }).first().click();
    await p.waitForTimeout(2500);
  }
  const main = p.locator("main");
  return {
    buttons: (await main.getByRole("button").allInnerTexts()).filter(Boolean).slice(0, 40),
    links: (await main.getByRole("link").allInnerTexts()).filter(Boolean).slice(0, 40),
    labels: (await main.locator("label").allInnerTexts()).filter(Boolean).slice(0, 40),
  };
};
