// RUN-IN-DEV-APP §5.2 in one go: tap Apply Register on the phone, read the number Studio shows on the open
// canvas, pick the same on the phone. The phone is the maintainer's, connected by them; the number match is the
// guide's own step for the Studio session open here.
import { execFileSync } from "node:child_process";
const phone = (...a) => execFileSync("python", ["-I", "phone.py", ...a], { encoding: "utf8" });

export default async (s) => {
  const p = s.page;
  phone("tapt", "Apply Register, open");
  let number = "";
  for (let i = 0; i < 20 && !number; i++) {
    await p.waitForTimeout(1000);
    const t = await p.locator("body").innerText();
    const m = t.match(/wants to join\s*\n+\s*(\d+)/);
    if (m) number = m[1];
  }
  if (!number) return { joined: false, reason: "Studio showed no number" };
  const picked = phone("tapt", `Pick ${number}`).trim();
  await p.waitForTimeout(4000);
  return { number, picked, phone: phone("full").split("\n").slice(0, 6) };
};
