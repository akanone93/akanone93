// Opens the Developer console's Device tab and lists its form controls (labels, roles, values), pressing nothing else.
export default async (s) => {
  const p = s.page;
  if (!(await p.getByText("Process flow", { exact: true }).isVisible().catch(() => false))) {
    await p.getByRole("button", { name: /developer console/i }).first().click();
    await p.waitForTimeout(1500);
  }
  await p.getByText("Device", { exact: true }).filter({ visible: true }).last().click();
  await p.waitForTimeout(1500);
  return await p.evaluate(() => [...document.querySelectorAll("input,select,button,textarea,[role=combobox]")]
    .filter((e) => e.offsetParent && e.getBoundingClientRect().top > window.innerHeight * 0.5)
    .map((e) => `${e.tagName}${e.getAttribute("role") ? "[" + e.getAttribute("role") + "]" : ""} label="${e.getAttribute("aria-label") || e.labels?.[0]?.innerText || ""}" text="${(e.innerText || e.value || e.placeholder || "").slice(0, 40)}"`));
};
