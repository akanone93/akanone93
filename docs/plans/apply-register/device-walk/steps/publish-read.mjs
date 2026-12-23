// Reads the Publish wizard's current step (main text and its buttons), pressing nothing.
export default async (s) => {
  const p = s.page;
  await p.waitForTimeout(1000);
  const buttons = await p.locator("main").getByRole("button").evaluateAll((els) =>
    els.map((e) => `${(e.innerText || e.getAttribute("aria-label") || "").trim().replace(/\s+/g, " ")}${e.disabled ? " [disabled]" : ""}`).filter(Boolean));
  const checks = await p.locator("main").getByRole("checkbox").evaluateAll((els) =>
    els.map((e) => `${e.getAttribute("aria-label") || e.closest("label")?.innerText || e.id}: ${e.getAttribute("aria-checked") ?? e.checked}`));
  return { buttons, checks };
};
