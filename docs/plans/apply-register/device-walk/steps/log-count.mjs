// The Developer console's Logs count (the number beside the tab), read without clicking anything but the console.
export default async (s) => {
  const p = s.page;
  if (!(await p.getByText("Process flow", { exact: true }).isVisible().catch(() => false))) {
    await p.getByRole("button", { name: /developer console/i }).first().click();
    await p.waitForTimeout(1500);
  }
  const body = await p.locator("body").innerText();
  const m = body.match(/\nLogs\n(\d+)\n/);
  return { logs: m ? Number(m[1]) : null, at: new Date().toISOString() };
};
