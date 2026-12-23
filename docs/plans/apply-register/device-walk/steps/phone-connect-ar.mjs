// RUN-IN-DEV-APP §4 for the Apply Register organisation, without a camera: Studio's Connect a phone from inside
// the organisation (in-app navigation keeps it the home organisation), the link from createPhoneSignIn typed into
// the Dev app's "Paste a link instead" (open and focused beforehand), then the number match.
import { execFileSync } from "node:child_process";
import ids from "../ids.json" with { type: "json" };

const phone = (...a) => execFileSync("python", ["-I", "phone.py", ...a], { encoding: "utf8" });

/** The string in field `want` of a protobuf message (Connect's binary answer, or JSON if it is that). */
function protoString(buf, want) {
  const text = buf.toString("utf8");
  if (text.trimStart().startsWith("{")) return JSON.parse(text).link;
  let i = 0;
  const varint = () => {
    let v = 0;
    let shift = 0;
    for (;;) {
      const b = buf[i++];
      v += (b & 0x7f) * 2 ** shift;
      if (!(b & 0x80)) return v;
      shift += 7;
    }
  };
  while (i < buf.length) {
    const key = varint();
    const field = Math.floor(key / 8);
    const wire = key & 7;
    if (wire === 2) {
      const len = varint();
      const v = buf.subarray(i, i + len);
      i += len;
      if (field === want) return v.toString("utf8");
    } else if (wire === 0) varint();
    else if (wire === 1) i += 8;
    else if (wire === 5) i += 4;
    else throw new Error(`wire type ${wire}`);
  }
  return "";
}

export default async (s) => {
  const p = s.page;
  await p.bringToFront();
  await p.goto(`http://localhost:8081/o/${ids.org}`, { waitUntil: "load" });
  await p.waitForTimeout(2500);
  // The account menu at the foot of the sidebar → Profile (client-side navigation).
  await p.getByText("dev@plux.localhost", { exact: true }).first().click();
  await p.waitForTimeout(800);
  await p.getByRole("menuitem", { name: /profile/i }).first().click();
  await p.waitForTimeout(1500);
  await p.getByRole("link", { name: "Phones", exact: true }).or(p.getByRole("tab", { name: "Phones" })).first().click();
  await p.waitForTimeout(1500);
  const crumb = await p.locator("header").first().innerText().catch(() => "");
  const created = p.waitForResponse((r) => r.url().includes("CreatePhoneSignIn"), { timeout: 60000 });
  await p.getByRole("button", { name: /connect a phone/i }).first().click();
  await s.stepUp(1500);
  const res = await created;
  const link = protoString(await res.body(), 2); // CreatePhoneSignInResponse.link
  if (!link) throw new Error("no link in CreatePhoneSignIn's answer");
  // Into the focused field of the Dev app's paste dialog, then Connect.
  phone("tap", "540", "657");
  phone("text", link);
  phone("tapt", "Connect");
  const dlg = p.getByRole("dialog").last();
  let number = "";
  for (let i = 0; i < 40 && !number; i++) {
    await p.waitForTimeout(1000);
    const t = await dlg.innerText().catch(() => "");
    const m = t.match(/Pick this number on .*?\n+\s*(\d+)/);
    if (m) number = m[1];
    if (/is connected/.test(t)) break;
  }
  let picked = "";
  if (number) picked = phone("tapt", number);
  let final = "";
  for (let i = 0; i < 20; i++) {
    await p.waitForTimeout(1000);
    final = await dlg.innerText().catch(() => "");
    if (/is connected|expired|failed|did not/i.test(final)) break;
  }
  return { crumb: crumb.slice(0, 80), linkScheme: link.split(":")[0], linkLength: link.length, number, picked, final: final.slice(0, 200) };
};
