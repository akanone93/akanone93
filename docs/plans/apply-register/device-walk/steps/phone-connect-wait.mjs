// RUN-IN-DEV-APP §4 with a person scanning: open Connect a phone, keep a fresh QR code on screen
// (renewing it when it lapses) and report the number to pick, until the phone is connected (max 10 min).
export default async (s) => {
  const p = s.page;
  await p.bringToFront();
  await p.goto("http://localhost:8081/me/phones", { waitUntil: "load" });
  await p.waitForTimeout(2000);
  await s.stepUp(200);
  await p.getByRole("button", { name: /connect a phone/i }).first().click();
  await s.stepUp(2500);
  const t0 = Date.now();
  let last = "";
  while (Date.now() - t0 < 10 * 60 * 1000) {
    await p.waitForTimeout(1000);
    const dlg = p.getByRole("dialog").last();
    const text = (await dlg.innerText().catch(() => "")).replace(/\d+ more seconds/, "N more seconds");
    if (text !== last) {
      console.log(`[${Math.round((Date.now() - t0) / 1000)}s] ${text.replace(/\n+/g, " | ").slice(0, 200)}`);
      last = text;
    }
    if (/connected/i.test(text) && !/connect a phone\s*\|?\s*open/i.test(text) && !(await dlg.locator("svg, canvas, img").count())) {
      // fall through to the final check
    }
    const again = dlg.getByRole("button", { name: /again|new code|try again|show a new/i });
    if (await again.count()) {
      await again.first().click();
      await s.stepUp(2000);
    }
    if (!(await p.getByRole("dialog").count())) {
      // Closed: either connected and closed by itself, or dismissed.
      break;
    }
    if (/is connected|connected\b/i.test(text) && !/scan/i.test(text)) break;
  }
  await p.waitForTimeout(2000);
  return (await p.locator("main").innerText()).split("Phones").slice(-1)[0].slice(0, 600);
};
