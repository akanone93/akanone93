// Guide §3.5, look: Administration › Restrictions form controls.
import ids from "../ids.json" with { type: "json" };
export default async (s) => {
  const p = s.page;
  await p.goto(`http://localhost:8081/o/${ids.org}/admin/restrictions`, { waitUntil: "load" });
  await p.waitForTimeout(3000);
  const main = p.locator("main");
  const controls = [];
  for (const el of await main.locator("input, button[role=combobox], select, textarea, [role=checkbox]").all()) {
    const id = await el.getAttribute("id");
    const label = (id && (await main.locator(`label[for="${id}"]`).innerText().catch(() => ""))) || (await el.getAttribute("aria-label")) || "";
    controls.push(`${await el.evaluate((e) => e.tagName + (e.getAttribute("role") ? ":" + e.getAttribute("role") : ""))} | ${label}`);
  }
  return { controls, buttons: (await main.getByRole("button").allInnerTexts()).filter(Boolean) };
};
