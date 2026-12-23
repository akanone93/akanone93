// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import type { TabMessage } from "./lock-controller.ts";
import { tabChannel } from "./lock-transport.ts";

const settle = () => new Promise((resolve) => setTimeout(resolve, 20));

describe("tabChannel (F1.3)", () => {
  test("a channel listened to, stopped and listened to again still posts and hears the other tabs (#339)", async () => {
    const mine = tabChannel("app", "plugin");
    const other = tabChannel("app", "plugin");
    const heard: TabMessage[] = [];
    const seen: TabMessage[] = [];
    other?.listen((m) => seen.push(m));
    mine?.listen(() => undefined)();
    // Posting after the stop used to throw: the stop had closed the only channel.
    expect(() => mine?.post({ type: "query" })).not.toThrow();
    const stop = mine?.listen((m) => heard.push(m));
    mine?.post({ type: "held", session: "tab-1" });
    other?.post({ type: "released", session: "tab-2" });
    await settle();
    expect(seen).toEqual([{ type: "query" }, { type: "held", session: "tab-1" }]);
    expect(heard).toEqual([{ type: "released", session: "tab-2" }]);
    stop?.();
  });
});
