// Reads the app's plugins (key → ID) through Studio's own API, as the guide's console script calls it; saves plugins.json.
import { writeFileSync } from "node:fs";
import ids from "../ids.json" with { type: "json" };
export default async (s) => {
  const p = s.page;
  await p.goto(`http://localhost:8081/o/${ids.org}`, { waitUntil: "load" });
  await p.waitForTimeout(2000);
  const out = await p.evaluate(async ({ org, app }) => {
    const call = async (m, b, csrf) => {
      const r = await fetch(`/api/plux.v1.${m}`, { method: "POST", credentials: "same-origin", body: JSON.stringify(b),
        headers: { "Content-Type": "application/json", "Connect-Protocol-Version": "1", "x-plux-organization": org, ...(csrf && { "x-csrf-token": csrf }) } });
      const j = await r.json();
      if (!r.ok) throw new Error(`${m}: ${j.message}`);
      return j;
    };
    const csrf = (await call("IdentityService/GetCurrentUser", {})).csrfToken;
    for (const m of ["PluginService/ListPlugins", "AppService/ListPlugins", "DocumentService/ListPlugins"]) {
      try {
        const j = await call(m, { appId: app }, csrf);
        return { method: m, plugins: (j.plugins ?? []).map((x) => ({ key: x.key, id: x.id, name: x.name })) };
      } catch (e) {
        // try the next service name
      }
    }
    return { error: "no ListPlugins" };
  }, ids);
  if (out.plugins) writeFileSync(new URL("../plugins.json", import.meta.url), JSON.stringify(Object.fromEntries(out.plugins.map((x) => [x.key, x.id])), null, 1));
  return out;
};
