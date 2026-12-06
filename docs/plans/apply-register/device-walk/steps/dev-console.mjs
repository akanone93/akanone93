// Opens the plugin canvas's Developer console (one click) and returns its text.
export default async (s) => {
  const p = s.page;
  const before = await p.locator("body").innerText();
  await p.getByRole("button", { name: /developer console/i }).first().click();
  await p.waitForTimeout(2500);
  const after = await p.locator("body").innerText();
  // What appeared: the lines that were not there before.
  const old = new Set(before.split("\n"));
  return after.split("\n").filter((l) => l.trim() && !old.has(l)).slice(0, 80).join("\n");
};
