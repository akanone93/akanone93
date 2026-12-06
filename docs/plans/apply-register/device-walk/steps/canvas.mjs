// Opens a plugin's canvas by its key (plugins.json) and leaves it open; Studio then compiles and sends the draft.
import ids from "../ids.json" with { type: "json" };
import plugins from "../plugins.json" with { type: "json" };
export default async (s, [key = "launch"]) => {
  const p = s.page;
  await p.goto(`http://localhost:8081/o/${ids.org}/apps/${ids.app}/plugins/${plugins[key]}`, { waitUntil: "load" });
  await p.waitForTimeout(8000);
  return { url: p.url(), viewport: p.viewportSize(), inner: await p.evaluate(() => [innerWidth, innerHeight]) };
};
