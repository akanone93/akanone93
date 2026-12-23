// Lists the app's assets by name, to compare with the kit's 52 files.
import { readdirSync } from "node:fs";
import ids from "../ids.json" with { type: "json" };

const KIT = "D:\\personal\\go\\claude\\plux3_cld\\ar-kit\\handoff\\apply-register";
export default async (s) => {
  const p = s.page;
  await p.goto(`http://localhost:8081/o/${ids.org}/apps/${ids.app}/assets`, { waitUntil: "load" });
  await p.waitForTimeout(4000);
  const text = await p.locator("main").innerText();
  const kit = [...readdirSync(`${KIT}\\assets`), ...readdirSync(`${KIT}\\fonts`)];
  const lower = text.toLowerCase();
  const missing = kit.filter((f) => !lower.includes(f.toLowerCase().replace(/\.[^.]+$/, "")));
  const counts = text.match(/(All|Images|Animations|Fonts|Videos|Icons|Other)\s*\n?\s*\d+/g);
  return { counts, missing };
};
