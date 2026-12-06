// Opens Studio's CLI approval page for the given code and leaves it for the maintainer: it clicks nothing.
export default async (s, [code]) => {
  const p = s.page;
  await p.goto(`http://localhost:8081/device?user_code=${code}`, { waitUntil: "load" });
  await p.waitForTimeout(3000);
  await p.bringToFront();
  const selects = await p.locator("select").evaluateAll((els) =>
    els.map((e) => ({ name: e.name || e.id, value: e.options[e.selectedIndex]?.text, options: [...e.options].map((o) => o.text) })));
  return { selects };
};
