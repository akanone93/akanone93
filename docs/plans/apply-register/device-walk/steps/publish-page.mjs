// Opens the app's Publish page and returns its text, pressing nothing.
import ids from "../ids.json" with { type: "json" };
export default async (s) => {
  const p = s.page;
  await p.goto(`http://localhost:8081/o/${ids.org}/apps/${ids.app}/publish`, { waitUntil: "load" });
  await p.waitForTimeout(12000);
  return { url: p.url() };
};
