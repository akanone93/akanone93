// Reads one tab of the open Developer console (default Logs): node run.mjs steps/console-tab.mjs Logs
export default async (s, [tab = "Logs"]) => {
  const p = s.page;
  if (!(await p.getByText("Process flow", { exact: true }).isVisible().catch(() => false))) {
    await p.getByRole("button", { name: /developer console/i }).first().click();
    await p.waitForTimeout(2000);
  }
  await p.getByText(tab, { exact: true }).filter({ visible: true }).first().click();
  await p.waitForTimeout(2000);
  // The console is the last region of the page; take what follows its tab row.
  const body = await p.locator("body").innerText();
  const i = body.lastIndexOf("Process flow");
  return body.slice(Math.max(0, i - 40), i + 4000);
};
