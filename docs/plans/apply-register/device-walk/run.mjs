// node run.mjs steps/<name>.mjs [args…] — runs one step module (default export async (s, args)) on the
// attached Studio page with the virtual key present, then screenshots and prints the page text.
import { open } from "./lib.mjs";
import { pathToFileURL } from "node:url";
import { resolve } from "node:path";

const [file, ...args] = process.argv.slice(2);
const step = (await import(pathToFileURL(resolve(file)).href)).default;
const s = await open();
let failed = false;
try {
  const out = await step(s, args);
  if (out !== undefined) console.log("RESULT:", typeof out === "string" ? out : JSON.stringify(out, null, 1));
} catch (e) {
  failed = true;
  console.log("STEP FAILED:", e.message.split("\n").slice(0, 6).join("\n"));
} finally {
  await s.page.waitForTimeout(1000);
  console.log("URL:", s.page.url());
  console.log("SHOT:", await s.shot(file.replace(/^.*[\\/]/, "").replace(/\.mjs$/, "")));
  const text = await s.page.locator("main").innerText().catch(() => s.page.locator("body").innerText());
  console.log(text.slice(0, 2500));
  await s.done();
  if (failed) process.exitCode = 1;
}
