// Signs Studio out (account menu › Sign out), so the next sign-in is a new Studio session.
export default async (s) => {
  const p = s.page;
  await p.goto("http://localhost:8081/", { waitUntil: "load" });
  await p.waitForTimeout(2500);
  await p.getByText("dev@plux.localhost", { exact: true }).first().click();
  await p.waitForTimeout(800);
  const items = await p.getByRole("menuitem").allInnerTexts();
  await p.getByRole("menuitem", { name: /sign out/i }).first().click();
  await p.waitForTimeout(3000);
  return { items, url: p.url() };
};
