// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { defaultPreview, withMock } from "../preview/switches.ts";
import { screenMocks } from "./screen-params.ts";

describe("[STU-130] screenMocks", () => {
  const sources = [{ id: "s1", name: "orders" }];
  test("a source cleared back to the default sends no mock; an explicit success is sent", () => {
    const set = withMock(defaultPreview, "s1", "error");
    expect(screenMocks("shop", sources, set.mockStates)).toEqual([{ source: "shop/orders", state: "error" }]);
    expect(screenMocks("shop", sources, withMock(set, "s1", "default").mockStates)).toEqual([]);
    expect(screenMocks("shop", sources, withMock(set, "s1", "success").mockStates)).toEqual([
      { source: "shop/orders", state: "success" },
    ]);
  });
});
