// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/** The distinct editors of the catalogue: one per property type and constraints, with the properties that use it. */

import { type PropDescriptor, type WidgetDescriptor, widgets } from "@plux/schema";

export interface Use {
  readonly widget: WidgetDescriptor;
  readonly prop: PropDescriptor;
}

export interface Editor {
  readonly key: string;
  readonly type: string;
  readonly constraints: PropDescriptor["constraints"];
  readonly uses: readonly Use[];
}

export function editors(): Editor[] {
  const by = new Map<string, Editor & { uses: Use[] }>();
  for (const widget of widgets) {
    for (const prop of widget.props) {
      const type = prop.type.replace(/\?$/, "");
      const key = `${type}${prop.constraints === undefined ? "" : ` ${JSON.stringify(prop.constraints)}`}`;
      let editor = by.get(key);
      if (editor === undefined) {
        editor = { key, type: prop.type, constraints: prop.constraints, uses: [] };
        by.set(key, editor);
      }
      editor.uses.push({ widget, prop });
    }
  }
  return [...by.values()];
}
