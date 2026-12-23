// Finds the join request Studio shows and returns the text around it (dialog, toast or device bay), pressing nothing.
export default async (s) => {
  const p = s.page;
  await p.waitForTimeout(800);
  const body = await p.locator("body").innerText();
  const i = body.search(/join|wants to|number/i);
  const dialogs = await p.getByRole("dialog").allInnerTexts().catch(() => []);
  const alerts = await p.getByRole("alert").allInnerTexts().catch(() => []);
  const status = await p.getByRole("status").allInnerTexts().catch(() => []);
  return { around: i >= 0 ? body.slice(Math.max(0, i - 150), i + 250) : null, dialogs, alerts, status };
};
