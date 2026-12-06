// Presses "Cancel request" on the open Publish wizard (nothing was built or published), and any confirm it asks.
export default async (s) => {
  const p = s.page;
  await p.getByRole("button", { name: "Cancel request" }).click();
  await p.waitForTimeout(1500);
  const dlg = p.getByRole("alertdialog").or(p.getByRole("dialog")).last();
  const text = (await dlg.innerText().catch(() => "")).slice(0, 300);
  if (text && !/Confirm it is you/i.test(text)) {
    await dlg.getByRole("button", { name: /cancel request|yes|confirm/i }).first().click().catch(() => {});
    await p.waitForTimeout(2000);
  }
  const stepped = await s.stepUp(1000);
  return { dialog: text, waitedForMaintainer: stepped, url: p.url() };
};
