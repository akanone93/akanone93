// RUN-IN-DEV-APP §5.2: the number Studio shows when the phone asks to join the open session.
export default async (s) => {
  const p = s.page;
  await p.waitForTimeout(1500);
  const dlg = p.getByRole("dialog").last();
  const text = (await dlg.innerText().catch(() => "")) || (await p.locator("body").innerText());
  const m = text.match(/\b(\d{2})\b/g);
  return { text: text.slice(0, 400), numbers: m };
};
