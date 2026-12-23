// Guide §4.1, look only: open New app and list what it offers.
const ORG = "01a2478a-6a15-7294-a680-f151bed2e9d4";
export default async (s) => {
  const p = s.page;
  await p.goto(`http://localhost:8081/o/${ORG}`, { waitUntil: "load" });
  await p.waitForTimeout(2500);
  const create = p.getByRole("button", { name: /create app|new app/i }).or(p.getByRole("link", { name: /create app|new app/i }));
  const found = await create.allInnerTexts();
  if (!found.length) return { found, buttons: await p.getByRole("button").allInnerTexts() };
  await create.first().click();
  await p.waitForTimeout(2500);
  return {
    found,
    url: p.url(),
    buttons: (await p.getByRole("button").allInnerTexts()).filter(Boolean),
    radios: await p.getByRole("radio").allInnerTexts(),
    tabs: await p.getByRole("tab").allInnerTexts(),
    fileInputs: await p.locator("input[type=file]").count(),
  };
};
