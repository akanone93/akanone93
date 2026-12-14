// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import type { RangeFinding } from "@plux/canvas";
import { frameCatalogue } from "../preview/frames.ts";
import { previewDevice } from "../preview/switches.ts";
import { CURRENT_DEVICE, maxTextScaleOf, rangeConfigs, rangeProblems, textScaledOf } from "./device-range.ts";
import { UNDER } from "./page-routes.ts";
import type { Node } from "./plugin-model.ts";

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

  test("a cut in the page a sheet or dialog is drawn over is that page's own finding, not the sheet's (build log row 488)", () => {
    const sheet = {
      path: "pages/wave.page.json",
      kind: "page",
      parsed: { id: "wave", root: { id: "pad", type: "Padding" } },
    };
    const under: RangeFinding = {
      screen: "wave",
      id: `${UNDER}fe`,
      type: "Flex",
      side: "right",
      pixels: 123,
      devices: ["android-small"],
      where: "every",
    };
    const words = (f: RangeFinding, widget: string) => `${widget} ${f.pixels}`;
    const problems = rangeProblems([under, { ...under, id: "pad" }], [sheet], words, String, String);
    expect(problems.map((p) => [p.file, p.path])).toEqual([["pages/wave.page.json", "/root"]]);
  });

  test("the sizes a page scales with the text are named for each widget drawn from it, to be worked out per scale (build log row 488)", () => {
    const scaled = (e: string) => ({ $expr: e });
    const designed = {
      id: "root",
      type: "Column",
      children: [
        {
          id: "box",
          type: "SizedBox",
          props: { height: scaled("160.0 * device.textScale"), width: scaled("page.w") },
          slots: {
            child: { id: "pad", type: "Padding", props: { padding: { all: scaled("8.0 * device?.textScale") } } },
          },
        },
      ],
    } as unknown as Node;
    // The canvas drew it at its own scale: the values are numbers now. A list's copy and the page under a sheet carry
    // other ids; a widget drawn in another's place (a component's root under its instance's id) is not the same widget.
    const drawn = {
      id: "root",
      type: "Column",
      children: [
        { id: "box", type: "SizedBox", props: { height: 160, width: 20 } },
        { id: "box~item1", type: "SizedBox", props: { height: 160 } },
        { id: "pad", type: "Padding", props: { padding: { all: 8 } } },
        { id: `${UNDER}box`, type: "SizedBox", props: { height: 160 } },
        { id: "box", type: "Card", props: { height: 3 } },
      ],
    } as unknown as Node;
    expect(textScaledOf(designed, drawn)).toEqual([
      { id: "box", path: ["props", "height"], expr: "160.0 * device.textScale" },
      { id: "box~item1", path: ["props", "height"], expr: "160.0 * device.textScale" },
      { id: "pad", path: ["props", "padding", "all"], expr: "8.0 * device?.textScale" },
    ]);
    expect(textScaledOf({ id: "root", type: "Column" } as unknown as Node, drawn)).toEqual([]);
  });
});
