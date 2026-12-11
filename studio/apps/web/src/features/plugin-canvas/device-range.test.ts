// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import type { RangeFinding } from "@plux/canvas";
import { frameCatalogue } from "../preview/frames.ts";
import { previewDevice } from "../preview/switches.ts";
import { CURRENT_DEVICE, maxTextScaleOf, rangeConfigs, rangeProblems } from "./device-range.ts";

const frame = (id: string) => {
  const found = frameCatalogue.find((f) => f.id === id);
  if (found === undefined) {
    throw new Error(`no frame ${id}`);
  }
  return previewDevice(found, "portrait", true);
};

const phones = ["android-small", "iphone-se", "galaxy-a", "iphone", "pixel", "iphone-pro-max"];

describe("the device range the canvas checks (build log row 453) [STU-057]", () => {
  test("every phone STU-057 names, at text scale 1 and the largest; the wider frames only for adaptive screens", () => {
    const configs = rangeConfigs(frame("android-small"), 2);
    const narrow = configs.filter((c) => c.adaptiveOnly !== true);
    expect([...new Set(narrow.map((c) => c.device))]).toEqual(phones);
    expect(narrow.filter((c) => c.device === "iphone-se").map((c) => [c.width, c.height, c.textScale])).toEqual([
      [375, 667, 1],
      [375, 667, 2],
    ]);
    // Each with its own system areas, as the canvas draws that frame.
    expect(narrow.find((c) => c.device === "iphone")?.padding).toEqual({ top: 47, right: 0, bottom: 34, left: 0 });
    expect([...new Set(configs.filter((c) => c.adaptiveOnly === true).map((c) => c.device))]).toEqual([
      "foldable",
      "ipad",
      "desktop",
    ]);
    expect(configs.some((c) => c.device === CURRENT_DEVICE)).toBe(false);
  });

  test("a frame of another size joins as the current one; on a tablet every screen is checked on the wide frames", () => {
    const custom = { ...frame("android-small"), width: 400, height: 780 };
    const withCustom = rangeConfigs(custom, 1.5);
    expect(withCustom.filter((c) => c.device === CURRENT_DEVICE).map((c) => [c.width, c.height, c.textScale])).toEqual([
      [400, 780, 1],
      [400, 780, 1.5],
    ]);
    const onTablet = rangeConfigs(frame("ipad"), 2);
    expect(onTablet.some((c) => c.adaptiveOnly === true)).toBe(false);
    expect(onTablet.some((c) => c.device === CURRENT_DEVICE)).toBe(false);
  });

  test("the largest text scale is the app's golden matrix's when it declares one above 1, else 2", () => {
    expect(maxTextScaleOf({ goldens: { matrix: { textScales: [1, 1.3] } } })).toBe(1.3);
    expect(maxTextScaleOf({ goldens: { matrix: { textScales: [1] } } })).toBe(2);
    expect(maxTextScaleOf({})).toBe(2);
    expect(maxTextScaleOf(undefined)).toBe(2);
  });

  test("each finding is one warning at its widget in its page, its devices named as a list", () => {
    const page = {
      path: "pages/home.page.json",
      kind: "page",
      parsed: { id: "home", root: { id: "root", type: "Column", children: [{ id: "row", type: "Row" }] } },
    };
    const finding: RangeFinding = {
      screen: "home",
      id: "row",
      type: "Row",
      side: "right",
      pixels: 28,
      devices: ["android-small", "iphone-se"],
      where: "narrow",
      limit: 380,
    };
    const problems = rangeProblems(
      [finding, { ...finding, screen: "gone" }],
      [page],
      (f, widget, devices) => `${widget} ${f.pixels} ${f.where} ${f.limit} [${devices}]`,
      (id) => id.toUpperCase(),
      (names) => names.join(" + "),
    );
    expect(problems).toEqual([
      {
        code: "PLX-4001",
        severity: "warning",
        file: "pages/home.page.json",
        path: "/root/children/0",
        message: "Row 28 narrow 380 [ANDROID-SMALL + IPHONE-SE]",
      },
    ]);
  });
});
