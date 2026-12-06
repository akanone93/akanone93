// node look.mjs <url-or-path> <shot-name> — opens a Studio page, waits, screenshots, prints its text.
import { open, STUDIO } from "./lib.mjs";

const [target = "/", name = "look"] = process.argv.slice(2);
const s = await open();
try {
  const url = target.startsWith("http") ? target : `${STUDIO}${target}`;
  if (target !== "-") await s.page.goto(url, { waitUntil: "load", timeout: 60000 });
  await s.page.waitForTimeout(3000);
  console.log("URL:", s.page.url());
  console.log("SHOT:", await s.shot(name));
  const text = await s.page.locator("body").innerText();
  console.log(text.slice(0, 3000));
} finally {
  await s.done();
}
