// node run.mjs steps/show.mjs <route> [language] — console › Device: sets the screen route (and language), presses Apply.
export default async (s, [route, lang = ""]) => {
  const p = s.page;
  if (!(await p.getByLabel("Screen route").isVisible().catch(() => false))) {
    if (!(await p.getByText("Process flow", { exact: true }).isVisible().catch(() => false))) {
      await p.getByRole("button", { name: /developer console/i }).first().click();
      await p.waitForTimeout(1200);
    }
    await p.getByText("Device", { exact: true }).filter({ visible: true }).last().click();
    await p.waitForTimeout(800);
  }
  await p.locator("input[aria-label=\"Screen route\"]").last().fill(route);
  await p.locator("input[aria-label=\"Language\"]").last().fill(lang);
  await p.getByRole("button", { name: "Apply", exact: true }).click();
  await p.waitForTimeout(2500);
  const body = await p.locator("body").innerText();
  const i = body.lastIndexOf("Reload screen");
  return body.slice(i, i + 300);
};
