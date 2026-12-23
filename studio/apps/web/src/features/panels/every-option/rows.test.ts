// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { enums, widgets } from "@plux/schema";
import { editorKind } from "../properties-model.ts";
import { inspectorSections } from "../right-dock.tsx";

const enumNames: ReadonlySet<string> = new Set(enums.map((e) => e.name));

/** The types a plain text field edits: text, and what is written as text (a date, a value of a type parameter). */
const TEXTS: ReadonlySet<string> = new Set(["string", "date", "dateTime", "T"]);

describe("[STU-061] [STU-062] the Properties tab has an editor for every property", () => {
  test("every property of every widget is a row, and none is typed as raw text for want of an editor", () => {
    const wrong: string[] = [];
    let count = 0;
    for (const w of widgets) {
      const rows = inspectorSections(w.props, [{}], "compact", "", false).flatMap((s) =>
        s.rows.map((r) => r.prop.name),
      );
      expect([w.type, rows.sort()]).toEqual([w.type, w.props.map((p) => p.name).sort()]);
      count += rows.length;
      for (const p of w.props) {
        const type = p.type.replace(/\?$/, "");
        if (editorKind(type, enumNames) === "text" && !TEXTS.has(type)) {
          wrong.push(`${w.type}.${p.name}: ${type}`);
        }
      }
    }
    expect(wrong).toEqual([]);
    expect(count).toBeGreaterThanOrEqual(1700);
  });

  test("the filter finds a field inside a property's value (E-B2-11)", () => {
    const field = widgets.find((w) => w.type === "TextField");
    const found = inspectorSections(field?.props ?? [], [{}], "compact", "label text", false);
    expect(found.flatMap((s) => s.rows.map((r) => r.prop.name))).toContain("decoration");
  });
});
