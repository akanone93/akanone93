// Guide §4.4, look: Design › Typography, the Host app fonts section and its controls.
import ids from "../ids.json" with { type: "json" };
export default async (s) => {
  const p = s.page;
  await p.goto(`http://localhost:8081/o/${ids.org}/apps/${ids.app}/design`, { waitUntil: "load" });
  await p.waitForTimeout(2500);
  await p.locator("main").getByText("Typography", { exact: true }).first().click();
  await p.waitForTimeout(2500);
  const main = p.locator("main");
  const text = await main.innerText();
  const i = text.search(/host app fonts/i);
  return {
    hostSection: i >= 0 ? text.slice(i, i + 1500) : "(no Host app fonts section)",
    buttons: (await main.getByRole("button").allInnerTexts()).filter(Boolean).slice(-25),
    labels: (await main.locator("label").allInnerTexts()).filter(Boolean),
  };
};
