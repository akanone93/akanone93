// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { globalRects } from "../../node-rects.ts";
import { RenderTestBox } from "../../test-box.ts";
import { BoxConstraints } from "../constraints.ts";
import { Size, TextDirection } from "../geometry.ts";
import { buildButton, type IconAlignment } from "./buttons.ts";
import { MaterialTapTargetSize, VisualDensity } from "./theme.ts";

/** A filled `.icon` button of an 18 pixel icon and a 60 by 20 label, laid out loosely. */
function iconButton(iconAlignment: IconAlignment | undefined, textDirection: TextDirection) {
  const icon = new RenderTestBox({ size: new Size(18, 18) });
  icon.debugId = "icon";
  const label = new RenderTestBox({ size: new Size(60, 20) });
  label.debugId = "label";
  const root = buildButton({
    kind: "filled",
    label,
    icon,
    ...(iconAlignment === undefined ? {} : { iconAlignment }),
    tapTargetSize: MaterialTapTargetSize.padded,
    density: VisualDensity.named("standard"),
    textDirection,
    textScale: 1,
  });
  root.debugId = "button";
  root.layout(new BoxConstraints({ maxWidth: 400, maxHeight: 400 }), { parentUsesSize: true });
  return globalRects(root);
}

describe("[STU-005] a FilledButton.icon lays its icon out as Flutter does", () => {
  test("the icon leads, 8 pixels before the label, inside padding of 16 and 24 (build log row 473)", () => {
    const rects = iconButton(undefined, TextDirection.ltr);
    expect(rects.get("button")?.w).toBe(16 + 18 + 8 + 60 + 24);
    expect(rects.get("icon")?.x).toBe(16);
    expect(rects.get("label")?.x).toBe(16 + 18 + 8);
    expect(iconButton("start", TextDirection.ltr)).toEqual(rects);
  });

  test("iconAlignment end puts the icon after the label; the padding stays (build log row 473)", () => {
    const rects = iconButton("end", TextDirection.ltr);
    expect(rects.get("button")?.w).toBe(16 + 18 + 8 + 60 + 24);
    expect(rects.get("label")?.x).toBe(16);
    expect(rects.get("icon")?.x).toBe(16 + 60 + 8);
  });

  test("start and end follow the reading direction (build log row 473)", () => {
    const start = iconButton("start", TextDirection.rtl);
    const end = iconButton("end", TextDirection.rtl);
    expect(start.get("icon")?.x ?? 0).toBeGreaterThan(start.get("label")?.x ?? 0);
    expect(end.get("icon")?.x ?? 0).toBeLessThan(end.get("label")?.x ?? 0);
  });
});
