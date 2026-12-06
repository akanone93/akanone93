// Guide §4.1 part 3: Create app (name and key from the archive); wait for Done and read it.
export default async (s) => {
  const p = s.page;
  const dlg = p.getByRole("dialog").filter({ hasText: "Create app" });
  await dlg.getByRole("button", { name: "Create app" }).click();
  await s.stepUp(3000);
  await dlg.getByText(/Step 3 of 3/).waitFor({ timeout: 120000 }).catch(() => {});
  await p.waitForTimeout(2000);
  return (await dlg.innerText().catch(() => "dialog closed")).slice(0, 6000);
};
