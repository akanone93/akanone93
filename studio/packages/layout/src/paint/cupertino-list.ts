// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * What `CupertinoListSection` and `CupertinoListTile` paint (STU-005): the section's background, the surface of its
 * group of rows and the hairlines between them, at the rects its layout reports (`<id>#group`, `<id>#divider<n>`), and
 * a tile's own background. The colours are Flutter's `CupertinoColors` for a light and a dark brightness.
 */

import type { PartsPaint } from "./fields.ts";
import { type BoxPaint, decorationPaint, type PaintTheme, type Rect, type Rgba, resolveColor } from "./paint.ts";

interface ListNode {
  readonly id: string;
  readonly props?: Record<string, unknown>;
}

const dynamic = (theme: PaintTheme, light: Rgba, dark: Rgba): Rgba =>
  theme.scheme.brightness === "dark" ? dark : light;

/** `CupertinoListSection.build`: background, rows' surface (or the given decoration), dividers in `separatorColor`. */
export function listSection(
  node: ListNode,
  r: Rect,
  theme: PaintTheme,
  rectOf: (id: string) => Rect | undefined,
): PartsPaint {
  const p = node.props ?? {};
  const background = resolveColor(p["backgroundColor"], theme) ?? dynamic(theme, 0xf2f2f7ff, 0x000000ff);
  const boxes: BoxPaint[] = [{ ...r, fill: background }];
  const group = rectOf(`${node.id}#group`);
  if (group !== undefined) {
    const given = p["decoration"] !== undefined;
    const own = given
      ? decorationPaint(p["decoration"], group, theme)
      : { ...group, fill: dynamic(theme, 0xffffffff, 0x1c1c1eff) };
    if (own !== undefined) {
      boxes.push(own);
    }
  }
  const line = resolveColor(p["separatorColor"], theme) ?? dynamic(theme, 0x3c3c4349, 0x54545899);
  for (let i = 0; ; i += 1) {
    const at = rectOf(`${node.id}#divider${i}`);
    if (at === undefined) {
      break;
    }
    boxes.push({ ...at, fill: line });
  }
  return { boxes, texts: [], glyphs: [] };
}

/** `CupertinoListTile.backgroundColor`, transparent by default; its activated colour shows only while tapped. */
export function listTile(node: ListNode, r: Rect, theme: PaintTheme): PartsPaint {
  const fill = resolveColor(node.props?.["backgroundColor"], theme);
  return { boxes: fill === undefined ? [] : [{ ...r, fill }], texts: [], glyphs: [] };
}
