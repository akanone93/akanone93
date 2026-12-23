// Validates the whole Apply Register draft on the server and counts its diagnostics by code and severity.
import ids from "../ids.json" with { type: "json" };
export default async (s) => {
  await s.page.goto(`http://localhost:8081/o/${ids.org}`, { waitUntil: "load" });
  await s.page.waitForTimeout(1500);
  return await s.page.evaluate(async ({ ids }) => {
    const h = { "Content-Type": "application/json", "Connect-Protocol-Version": "1", "x-plux-organization": ids.org };
    const me = await (await fetch("/api/plux.v1.IdentityService/GetCurrentUser", { method: "POST", credentials: "same-origin", body: "{}", headers: h })).json();
    const r = await fetch("/api/plux.v1.DocumentService/ValidateDraft", { method: "POST", credentials: "same-origin",
      body: JSON.stringify({ appId: ids.app }), headers: { ...h, "x-csrf-token": me.csrfToken } });
    const j = await r.json();
    if (!r.ok) return `${j.code} ${j.message}`;
    const by = {};
    for (const d of j.diagnostics ?? []) { const k = `${d.severity ?? "?"} ${d.code}`; by[k] = (by[k] ?? 0) + 1; }
    const errors = (j.diagnostics ?? []).filter((d) => /ERROR/i.test(d.severity ?? "")).slice(0, 5).map((d) => `${d.code} ${d.file ?? ""} ${d.pointer ?? ""} ${d.message}`.slice(0, 200));
    return { total: (j.diagnostics ?? []).length, by, errors };
  }, { ids });
};
