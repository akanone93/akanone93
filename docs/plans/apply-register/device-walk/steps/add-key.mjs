// Guide §3.1: Profile › Security keys › Add security key (answered by the virtual authenticator).
export default async (s) => {
  const p = s.page;
  await p.goto("http://localhost:8081/me/security-keys", { waitUntil: "load" });
  await p.waitForTimeout(1500);
  await p.getByLabel("Name of the new key").fill("Virtual key (overnight walk)");
  await p.getByRole("button", { name: /add security key/i }).first().click();
  await p.waitForTimeout(5000);
  return { credentials: await s.save() };
};
