// Guide §4.1 part 1: Create app › From a .plux archive › Next; pick apply-register.plux; list the next step.
const ORG = "01a2478a-6a15-7294-a680-f151bed2e9d4";
const ARCHIVE = "D:\\personal\\go\\claude\\plux3_cld\\apply-register.plux";
export default async (s) => {
  const p = s.page;
  let dlg = p.getByRole("dialog").filter({ hasText: "Create app" });
  if (!(await dlg.isVisible().catch(() => false))) {
    await p.goto(`http://localhost:8081/o/${ORG}`, { waitUntil: "load" });
    await p.waitForTimeout(2500);
    await p.getByRole("button", { name: "Create app" }).first().click();
    await p.waitForTimeout(1500);
    dlg = p.getByRole("dialog").filter({ hasText: "Create app" });
  }
  await dlg.getByText("From a .plux archive", { exact: true }).click();
  await dlg.getByRole("button", { name: "Next" }).click();
  await p.waitForTimeout(1500);
  const inputs = dlg.locator("input[type=file]");
  const n = await inputs.count();
  if (n) {
    await inputs.first().setInputFiles(ARCHIVE);
    await p.waitForTimeout(8000);
  }
  return {
    fileInputs: n,
    heading: await dlg.getByRole("heading").allInnerTexts(),
    buttons: (await dlg.getByRole("button").allInnerTexts()).filter(Boolean),
    labels: (await dlg.locator("label").allInnerTexts()).filter(Boolean),
    text: (await dlg.innerText()).slice(0, 1500),
  };
};
