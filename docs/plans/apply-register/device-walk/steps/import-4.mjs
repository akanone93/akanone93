// Guide §4.1 part 4: leave the Done step (open the app) and report the app's address and canvas.
export default async (s) => {
  const p = s.page;
  const dlg = p.getByRole("dialog").filter({ hasText: "Create app" });
  const buttons = (await dlg.getByRole("button").allInnerTexts().catch(() => [])).filter(Boolean);
  const open = dlg.getByRole("button", { name: /open|go to|done|close/i }).or(dlg.getByRole("link", { name: /open/i }));
  if (await open.count()) await open.last().click();
  await p.waitForTimeout(5000);
  return { buttons, url: p.url() };
};
