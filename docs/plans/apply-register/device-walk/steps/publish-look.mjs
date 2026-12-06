// App canvas › the toolbar's publish button: returns the dialog or page it opens, pressing nothing in it.
import ids from "../ids.json" with { type: "json" };
export default async (s) => {
  const p = s.page;
  await p.goto(`http://localhost:8081/o/${ids.org}/apps/${ids.app}`, { waitUntil: "load" });
  await p.waitForTimeout(4000);
  const buttons = await p.getByRole("button").evaluateAll((els) =>
    els.map((e) => (e.getAttribute("aria-label") || e.innerText || "").trim()).filter(Boolean).filter((t) => !/^(Link|Native screen)|, plugin /.test(t)).slice(0, 60));
  return { buttons };
};
