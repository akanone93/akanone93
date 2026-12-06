// RUN-IN-DEV-APP §5.1: app canvas › double-click a plugin (default Launch) and leave its canvas open.
import ids from "../ids.json" with { type: "json" };
export default async (s, [plugin = "Launch"]) => {
  const p = s.page;
  await p.goto(`http://localhost:8081/o/${ids.org}/apps/${ids.app}`, { waitUntil: "load" });
  await p.waitForTimeout(4000);
  await p.getByText(plugin, { exact: true }).filter({ visible: true }).first().dblclick();
  await p.waitForTimeout(8000);
  return { url: p.url() };
};
