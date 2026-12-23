// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// The look of every property (STU-005): the canvas styles widgets from their
// descriptors, so a property that changes how a widget looks on the device
// changes what the canvas lays out or paints. `no-look.ts` names the
// properties a still picture cannot show; `gaps/` lists, by family, those the
// canvas does not draw yet. A gap that is closed leaves its list, and a new
// property is drawn, or named in one of the two.

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { loadCanvasKit, testParagraphEngine } from "../../../test-support/canvaskit.ts";
import { TextDirection } from "../../flutter/geometry.ts";
import { colorSchemeFromSeed } from "../../index.ts";
import type { CanvasKitParagraphEngine } from "../../text/canvaskit-engine.ts";
import { defaultScreenTheme, layoutScreen, type WidgetNode } from "../screen.ts";
import { hasNoLook } from "./no-look.ts";
import { type Base, basesOf, type Descriptor, descriptors, type Field, samplesOf, screenOf } from "./samples.ts";

let engine: CanvasKitParagraphEngine;
beforeAll(async () => {
  engine = testParagraphEngine(await loadCanvasKit());
});
afterAll(() => {
  engine.dispose();
});

const theme = { ...defaultScreenTheme, width: 360, fontFamilies: ["NotoSans"] };
const paint = { scheme: colorSchemeFromSeed(0xff6750a4, false) };

/** Everything the canvas lays out and paints for a screen, as text. */
const drawn = (node: WidgetNode, platform: Base["platform"], covered?: boolean): string =>
  JSON.stringify(
    layoutScreen(node, {
      engine,
      theme,
      textScale: 1,
      textDirection: TextDirection.ltr,
      ...(covered === true ? { viewPadding: { top: 47, right: 12, bottom: 34, left: 12 } } : {}),
      paint: platform === undefined ? paint : { ...paint, platform },
    }),
    (_, value: unknown) => (value instanceof Map ? [...value] : value),
  );

/** Whether any sample of `prop` draws the widget differently in one of its states. */
function shows(d: Descriptor, prop: Field, bases: readonly { base: Base; plain: string }[]): boolean {
  const samples = samplesOf(prop.type);
  return bases.some(({ base, plain }) => {
    const of = (value: unknown) => drawn(screenOf(d, base, { [prop.name]: value }), base.platform, base.covered);
    const first = of(samples[0]);
    return (first !== plain && !(prop.name in base.props)) || samples.slice(1).some((value) => of(value) !== first);
  });
}

type Gaps = Readonly<Record<string, readonly string[]>>;
const folder = join(import.meta.dir, "gaps");
const families = readdirSync(folder).map((file) => ({
  name: file.slice(0, -".json".length),
  gaps: JSON.parse(readFileSync(join(folder, file), "utf8")) as Gaps,
}));

describe("[STU-005] every property with a look changes the canvas", () => {
  test("each widget is in one family", () => {
    expect(families.flatMap((f) => Object.keys(f.gaps)).sort()).toEqual(descriptors.map((d) => d.name).sort());
  });

  for (const family of families) {
    test(`${family.name}: the properties the canvas does not draw are the listed ones`, () => {
      const ignored: Record<string, string[]> = {};
      for (const d of descriptors.filter((x) => x.name in family.gaps)) {
        const bases = basesOf(d).map((base) => ({
          base,
          plain: drawn(screenOf(d, base, {}), base.platform, base.covered),
        }));
        ignored[d.name] = d.props.filter((p) => !hasNoLook(d.name, p.name) && !shows(d, p, bases)).map((p) => p.name);
      }
      expect(ignored).toEqual(family.gaps as Record<string, string[]>);
    });
  }
});
