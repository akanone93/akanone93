// Lists the draft's document paths that end with args[0] (plugin and path as DocumentService names them).
import ids from "../ids.json" with { type: "json" };
export default async (s, args) => {
  await s.page.goto(`http://localhost:8081/o/${ids.org}`, { waitUntil: "load" });
  await s.page.waitForTimeout(1500);
  return await s.page.evaluate(async ({ ids, suffix }) => {
    const me = await (await fetch(`/api/plux.v1.IdentityService/GetCurrentUser`, { method: "POST", credentials: "same-origin",
      body: "{}", headers: { "Content-Type": "application/json", "Connect-Protocol-Version": "1" } })).json();
    const r = await fetch(`/api/plux.v1.DocumentService/ListDocuments`, { method: "POST", credentials: "same-origin",
      body: JSON.stringify({ appId: ids.app, allPlugins: true, page: { size: 500 } }),
      headers: { "Content-Type": "application/json", "Connect-Protocol-Version": "1", "x-plux-organization": ids.org, "x-csrf-token": me.csrfToken } });
    const j = await r.json();
    if (!r.ok) return `${j.code} ${j.message}`;
    return (j.documents ?? []).filter((d) => d.path.endsWith(suffix)).map((d) => `${d.pluginId || "-"} ${d.path} r${d.revision}`);
  }, { ids, suffix: args[0] ?? "plugin.json" });
};
