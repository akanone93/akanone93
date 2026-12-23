// Says whether Studio's session in the driver Chrome is signed in, and as whom (no secrets).
export default async (s) => {
  await s.page.goto("http://localhost:8081/", { waitUntil: "load" });
  await s.page.waitForTimeout(2500);
  return await s.page.evaluate(async () => {
    const r = await fetch("/api/plux.v1.IdentityService/GetCurrentUser", { method: "POST", credentials: "same-origin",
      headers: { "Content-Type": "application/json", "Connect-Protocol-Version": "1" }, body: "{}" });
    const j = await r.json();
    return r.ok ? `signed in as ${j.user?.email ?? "?"}` : `not signed in: ${r.status} ${j.code}`;
  });
};
