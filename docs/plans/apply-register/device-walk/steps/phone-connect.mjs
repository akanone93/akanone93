// RUN-IN-DEV-APP §4: Profile › Phones › Connect a phone; prints the link the code carries (for "Paste a link instead").
export default async (s) => {
  const p = s.page;
  await p.goto("http://localhost:8081/me/phones", { waitUntil: "load" });
  await p.waitForTimeout(2500);
  await s.stepUp(200);
  await p.getByRole("button", { name: /connect a phone/i }).first().click();
  await s.stepUp(3000);
  await p.waitForTimeout(3000);
  const dlg = p.getByRole("dialog");
  const scope = (await dlg.count()) ? dlg.last() : p.locator("main");
  const text = await scope.innerText();
  // The link: a copyable field, an anchor, or the QR's data in an attribute.
  const fields = await scope.locator("input, textarea").evaluateAll((els) => els.map((e) => e.value));
  const anchors = await scope.locator("a").evaluateAll((els) => els.map((e) => e.href));
  const buttons = (await scope.getByRole("button").allInnerTexts()).filter(Boolean);
  return { text: text.slice(0, 1200), fields, anchors, buttons };
};
