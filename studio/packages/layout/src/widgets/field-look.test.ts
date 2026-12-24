// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// How a text field shows its own properties on the canvas (STU-005): the
// numbers are Flutter 3.47.5's, from material/text_field.dart,
// material/input_decorator.dart (_InputDecoratorDefaultsM3) and
// rendering/editable.dart (_preferredHeight).

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { loadCanvasKit, testParagraphEngine } from "../../test-support/canvaskit.ts";
import { TextDirection } from "../flutter/geometry.ts";
import { colorSchemeFromSeed } from "../material-color/scheme.ts";
import { roleColor, withOpacity } from "../paint/paint.ts";
import type { CanvasKitParagraphEngine } from "../text/canvaskit-engine.ts";
import { defaultScreenTheme, layoutScreen, type Placed } from "./screen.ts";

let engine: CanvasKitParagraphEngine;
beforeAll(async () => {
  engine = testParagraphEngine(await loadCanvasKit());
});
afterAll(() => {
  engine.dispose();
});

const paint = { scheme: colorSchemeFromSeed(0xff6750a4, false) };
const onSurface = roleColor(paint, "onSurface");
const faded = withOpacity(onSurface, 0.38);

/** The box of a text field on a page 360 wide. */
function field(props: Record<string, unknown>, rtl = false): Placed {
  const { boxes } = layoutScreen(
    { id: "p", type: "Column", children: [{ id: "n", type: "TextField", props }] },
    {
      engine,
      theme: { ...defaultScreenTheme, width: 360, fontFamilies: ["NotoSans"] },
      textDirection: rtl ? TextDirection.rtl : TextDirection.ltr,
      deviceHeight: 640,
      paint: { ...paint, rtl },
    },
  );
  const box = boxes.find((b) => b.id === "n");
  if (box === undefined) {
    throw new Error("no field");
  }
  return box;
}

const texts = (b: Placed) => b.paint?.texts ?? [];

describe("[STU-005] a text field's own properties", () => {
  test("its text is in its style, which its height follows; its hint too, in the hint's colour", () => {
    const style = { fontSize: 32, height: 1.5, fontWeight: "w700", color: "#FF0000FF" };
    const typed = field({ value: "Hi", style });
    // 8 above and below the line of an underlined field without a label (input_decorator.dart:2621): 48 of line here,
    // where a line of 24 is under the 48 a field has at least (:1124).
    expect([typed.h, field({ value: "Hi" }).h]).toEqual([48 + 16, 48]);
    expect(texts(typed)[0]).toMatchObject({ style: { size: 32, height: 1.5, weight: 700 }, color: 0xff0000ff });
    const hint = texts(field({ decoration: { hintText: "Name" }, style }))[0];
    expect(hint).toMatchObject({ style: { size: 32 }, color: roleColor(paint, "onSurfaceVariant") });
  });

  test("its text stands where textAlign puts it, at the right of a right-to-left page's field by default", () => {
    const at = (props: Record<string, unknown>, rtl = false) => texts(field({ value: "Hi", ...props }, rtl))[0];
    expect(at({})?.align).toBeUndefined();
    expect(at({ textAlign: "center" })).toMatchObject({ x: 0, w: 360, align: "center" });
    expect(at({ textAlign: "end" })).toMatchObject({ x: 0, w: 360, align: "end" });
    expect(at({ textAlign: "right" })?.align).toBe("end");
    expect(at({}, true)).toMatchObject({ x: 0, w: 360, align: "end" });
    expect(at({ textAlign: "end" }, true)?.align).toBeUndefined();
    const outlined = { decoration: { hintText: "Name", border: "outline" }, textAlign: "end" };
    // Inside the padding of 12 (input_decorator.dart:2611) and the 4 beside the input (_kInputExtraPadding, :48).
    expect(texts(field(outlined))[0]).toMatchObject({ x: 16, w: 328, align: "end" });
  });

  test("maxLines alone is its height in lines; with minLines it grows with its text between them", () => {
    // Lines of 24, and 8 above and below them.
    const high = (lines: number) => lines * 24 + 16;
    expect(field({ value: "Hi", maxLines: 4 }).h).toBe(high(4));
    expect(field({ value: "Hi", maxLines: 4, minLines: 2 }).h).toBe(high(2));
    const long = "word ".repeat(30);
    const three = field({ value: "a\nb\nc", maxLines: 4, minLines: 2 });
    expect(three.h).toBe(high(3));
    expect(texts(three)[0]?.lines).toBe(3);
    const full = field({ value: long.repeat(3), maxLines: 4, minLines: 2 });
    expect(full.h).toBe(high(4));
    expect(texts(full)[0]?.lines).toBe(4);
  });

  test("a disabled field is faded: 38% its texts and underline, 12% its outline, 4% its fill", () => {
    const line = field({ value: "Hi", enabled: false, decoration: { labelText: "Name", helperText: "Help" } });
    expect(texts(line).map((t) => t.color)).toEqual([faded, faded, faded]);
    expect(line.paint?.boxes[0]?.border).toMatchObject({ kind: "sides", bottom: { color: faded } });
    const outline = field({ enabled: false, decoration: { border: "outline" } });
    expect(outline.paint?.boxes[0]?.border).toMatchObject({ side: { color: withOpacity(onSurface, 0.12) } });
    const filled = field({ enabled: false, decoration: { filled: true } });
    expect(filled.paint?.boxes[0]?.fill).toBe(withOpacity(onSurface, 0.04));
    // A colour of its own stays.
    expect(texts(field({ value: "Hi", enabled: false, style: { color: "#FF0000FF" } }))[0]?.color).toBe(0xff0000ff);
  });
});
