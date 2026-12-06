// Reads Typography's per-script family lists and the Font file control's options.
import ids from "../ids.json" with { type: "json" };
export default async (s) => {
  const p = s.page;
  await p.goto(`http://localhost:8081/o/${ids.org}/apps/${ids.app}/design/typography`, { waitUntil: "load" });
  await p.waitForTimeout(3000);
  const main = p.locator("main");
  const scripts = {};
  for (const sc of ["Latin", "Cyrillic", "Arabic", "Devanagari", "Ethiopic"]) {
    scripts[sc] = await main.getByLabel(`Font families for ${sc}, first choice first, separated by commas`).inputValue().catch((e) => `? ${e.message.slice(0, 60)}`);
  }
  const file = main.getByLabel("Font file", { exact: true });
  const tag = await file.evaluate((el) => `${el.tagName} role=${el.getAttribute("role")}`).catch(() => "?");
  let options = [];
  if (tag.startsWith("SELECT")) options = await file.locator("option").allInnerTexts();
  else {
    await file.click().catch(() => {});
    await p.waitForTimeout(800);
    options = await p.getByRole("option").allInnerTexts();
    await p.keyboard.press("Escape");
  }
  return { scripts, fileControl: tag, options };
};
