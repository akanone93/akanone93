// Guide §4.4: Design › Typography › Host app fonts, each family with its uploaded file.
import ids from "../ids.json" with { type: "json" };
const FONTS = [
  ["Inter", "fonts/inter-variable.ttf"],
  ["Noto Naskh Arabic", "fonts/notonaskharabic.ttf"],
  ["Noto Sans Ethiopic", "fonts/notosansethiopic.ttf"],
  ["IBM Plex Sans", "fonts/ibmplexsans.ttf"],
  ["Source Serif 4", "fonts/sourceserif4.otf"],
  ["JetBrains Mono", "fonts/jetbrainsmono.ttf"],
];
export default async (s) => {
  const p = s.page;
  await p.goto(`http://localhost:8081/o/${ids.org}/apps/${ids.app}/design/typography`, { waitUntil: "load" });
  await p.waitForTimeout(3000);
  const main = p.locator("main");
  const added = [];
  for (const [family, file] of FONTS) {
    const section = (await main.innerText()).split(/Host app fonts/i)[1] ?? "";
    if (section.includes(file)) continue;
    await main.getByLabel("Font family", { exact: true }).fill(family);
    await main.getByLabel("Font file", { exact: true }).click();
    await p.getByRole("option", { name: file, exact: true }).click();
    await main.getByRole("button", { name: "Add font" }).click();
    await s.stepUp(1500);
    await p.waitForTimeout(1500);
    added.push(family);
  }
  const text = await main.innerText();
  return { added, section: (text.split(/Host app fonts/i)[1] ?? "").slice(0, 900) };
};
