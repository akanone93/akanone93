// Row 360, option C: each static source of the Apply Register draft gets config = {"value": <its mock>} (dry run
// unless args[0] === "write"). Prints what changes, never document contents beyond the source names.
import ids from "../ids.json" with { type: "json" };
import plugins from "../plugins.json" with { type: "json" };
export default async (s, args) => {
  const write = args[0] === "write";
  await s.page.goto(`http://localhost:8081/o/${ids.org}`, { waitUntil: "load" });
  await s.page.waitForTimeout(2000);
  return await s.page.evaluate(async ({ ids, plugins, write }) => {
    let csrf = "";
    const call = async (m, b) => {
      const r = await fetch(`/api/plux.v1.${m}`, { method: "POST", credentials: "same-origin", body: JSON.stringify(b),
        headers: { "Content-Type": "application/json", "Connect-Protocol-Version": "1", "x-plux-organization": ids.org, ...(csrf && { "x-csrf-token": csrf }) } });
      const j = await r.json();
      if (!r.ok) throw new Error(`${m}: ${j.code} ${j.message}`);
      return j;
    };
    csrf = (await call("IdentityService/GetCurrentUser", {})).csrfToken;
    const dec = (b64) => JSON.parse(new TextDecoder().decode(Uint8Array.from(atob(b64), (c) => c.charCodeAt(0))));
    const enc = (o) => btoa(String.fromCharCode(...new TextEncoder().encode(JSON.stringify(o, null, 2) + "\n")));
    const targets = [["", "app.json"], [plugins.cityrun, "plugins/cityrun/plugin.json"], [plugins.devconf, "plugins/devconf/plugin.json"], [plugins.maintainers, "plugins/maintainers/plugin.json"]];
    const out = [];
    for (const [pluginId, path] of targets) {
      const d = (await call("DocumentService/GetDocument", { appId: ids.app, pluginId, path })).document;
      const doc = dec(d.content);
      let changed = 0;
      for (const src of doc.dataSources ?? []) {
        if (src.kind !== "static") continue;
        const before = JSON.stringify(src.config ?? null);
        src.config = { value: src.mock };
        out.push(`${pluginId || "app"}/${path} ${src.name}: config ${before.slice(0, 40)} -> value (${Array.isArray(src.mock) ? src.mock.length + " items" : typeof src.mock})`);
        changed++;
      }
      if (write && changed) {
        const r = await call("DocumentService/PutDocument", { appId: ids.app, pluginId, path, content: enc(doc), ifRevision: d.revision });
        out.push(`  written revision ${r.document?.revision}`);
      }
    }
    return out;
  }, { ids, plugins, write });
};
