// Guide §4.1 part 2: Next to Details; check name and key; list the controls (does not create yet).
export default async (s) => {
  const p = s.page;
  const dlg = p.getByRole("dialog").filter({ hasText: "Create app" });
  await dlg.getByRole("button", { name: "Next" }).click();
  await p.waitForTimeout(3000);
  const fields = {};
  for (const input of await dlg.locator("input:not([type=radio]):not([type=file]), textarea").all()) {
    const id = await input.getAttribute("id");
    const label = id ? await dlg.locator(`label[for="${id}"]`).innerText().catch(() => "") : "";
    fields[label || (await input.getAttribute("name")) || "?"] = await input.inputValue();
  }
  return {
    heading: await dlg.getByRole("heading").allInnerTexts(),
    fields,
    buttons: (await dlg.getByRole("button").allInnerTexts()).filter(Boolean),
    text: (await dlg.innerText()).slice(0, 2500),
  };
};
