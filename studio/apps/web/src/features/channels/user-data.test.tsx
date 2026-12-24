// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, screen } from "@testing-library/react";
import { orgA, renderApp } from "../../test-harness.tsx";

afterEach(cleanup);

const app = (ussd: object | undefined) => ({
  kind: "app",
  path: "app.json",
  json: { key: "shop", channels: ussd === undefined ? {} : { ussd } },
});

const plugins = {
  p1: [
    { kind: "plugin", path: "plugins/pay/plugin.json", json: { key: "pay" } },
    { kind: "page", path: "plugins/pay/pages/a.json", json: { actions: [{ steps: [{ id: "s", action: "kvSet" }] }] } },
  ],
  p2: [{ kind: "plugin", path: "plugins/news/plugin.json", json: { key: "news" } }],
};

const open = (ussd: object | undefined) =>
  renderApp(`/o/${orgA}/ussd/user-data`, {
    permissions: ["ussd.view", "app.read"],
    appDocuments: [app(ussd)],
    pluginDocuments: plugins,
  });

describe("user-data store", () => {
  // Verifies: STU-146.
  test("explains both modes, warns about switching and lists what stores [STU-146]", async () => {
    open({ userData: "plux" });
    await screen.findByText("Switching moves no data", {}, { timeout: 10_000 });
    expect(screen.getByText(/^Hosted by Plux:/)).toBeTruthy();
    expect(screen.getByText(/^Held by the institution:/)).toBeTruthy();
    expect((await screen.findByRole("combobox", { name: "User-data store" })).textContent).toContain("Hosted by Plux");
    expect(screen.getByText("pay")).toBeTruthy();
    expect(screen.queryByText("news") === null).toBe(true);
  });

  // Verifies: STU-146.
  test("does not turn USSD on by itself [STU-146]", async () => {
    open(undefined);
    await screen.findByText(/USSD is not turned on/, {}, { timeout: 10_000 });
    const box = screen.getByRole("combobox", { name: "User-data store" });
    expect(box.matches(":disabled, [aria-disabled=true], [data-disabled]")).toBe(true);
  });
});
