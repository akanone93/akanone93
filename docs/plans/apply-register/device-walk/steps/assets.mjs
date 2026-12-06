// Guide §4.3: App canvas › Assets: upload every file of KIT/assets and KIT/fonts (52 files).
import { readdirSync } from "node:fs";
import ids from "../ids.json" with { type: "json" };

const KIT = "D:\\personal\\go\\claude\\plux3_cld\\ar-kit\\handoff\\apply-register";
export default async (s) => {
  const p = s.page;
  await p.goto(`http://localhost:8081/o/${ids.org}/apps/${ids.app}/assets`, { waitUntil: "load" });
  await p.waitForTimeout(2500);
  const files = [
    ...readdirSync(`${KIT}\\assets`).map((f) => `${KIT}\\assets\\${f}`),
    ...readdirSync(`${KIT}\\fonts`).map((f) => `${KIT}\\fonts\\${f}`),
  ];
  const input = p.locator("input[type=file]").first();
  const multiple = await input.getAttribute("multiple");
  if (multiple !== null) {
    await input.setInputFiles(files);
  } else {
    for (const f of files) {
      await input.setInputFiles(f);
      await p.waitForTimeout(1200);
    }
  }
  // Wait until the uploads settle.
  for (let i = 0; i < 60; i++) {
    await p.waitForTimeout(3000);
    const busy = await p.getByText(/uploading|processing|%/i).count();
    if (!busy) break;
  }
  await s.stepUp(1000);
  const body = await p.locator("main").innerText();
  return { sent: files.length, multiple: multiple !== null, errors: (body.match(/.*(fail|error|refus|not accepted).*/gi) ?? []).slice(0, 10) };
};
