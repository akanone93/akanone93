// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { Button, Icon, Input } from "@plux/ui";
import { type ReactElement, type ReactNode, useState } from "react";
import type { panelMessages } from "./panels.messages.ts";

/** The key and value types of a `map<…>` property type. */
export function mapTypes(type: string): { readonly key: string; readonly value: string } {
  const [key = "string", value = "string"] = type.replace(/\?$/, "").slice("map<".length, -1).split(",");
  return { key, value };
}

/** The name of one entry: typed freely, written on Enter or on leaving the field, never over another entry. */
function EntryName(p: {
  readonly label: string;
  readonly name: string;
  readonly readOnly: boolean;
  readonly onRename: (name: string) => boolean;
}): ReactElement {
  const [text, setText] = useState(p.name);
  const commit = () => {
    if (text !== p.name && !p.onRename(text)) {
      setText(p.name);
    }
  };
  return (
    <Input
      aria-label={p.label}
      value={text}
      dir="ltr"
      readOnly={p.readOnly}
      onChange={(e) => setText(e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => {
        if (e.key === "Enter") {
          commit();
        }
      }}
    />
  );
}

/** A `map<…>` value as rows of a name and its value, with Add and Remove. */
export function MapEditor(p: {
  readonly value: unknown;
  readonly empty: unknown;
  readonly readOnly: boolean;
  readonly m: ReturnType<typeof panelMessages>;
  readonly onChange: (value: unknown) => void;
  readonly onEnd: () => void;
  /** The editor of the value of the entry named `key`. */
  readonly children: (key: string, value: unknown, set: (value: unknown) => void) => ReactNode;
}): ReactElement {
  const map = (typeof p.value === "object" && p.value !== null ? p.value : {}) as Record<string, unknown>;
  const entries = Object.entries(map);
  const write = (next: readonly (readonly [string, unknown])[]) => {
    p.onChange(next.length === 0 ? undefined : Object.fromEntries(next));
  };
  const add = () => {
    let n = entries.length + 1;
    while (`key${n}` in map) {
      n += 1;
    }
    write([...entries, [`key${n}`, p.empty]]);
    p.onEnd();
  };
  return (
    <div className="flex flex-col gap-2">
      {entries.map(([key, value], i) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: an entry keeps its row while its name is typed over
        <div key={i} className="flex items-center gap-2">
          <EntryName
            key={key}
            label={p.m.mapKey(i + 1)}
            name={key}
            readOnly={p.readOnly}
            onRename={(to) => {
              if (to === "" || to in map) {
                return false;
              }
              write(entries.map((e, j) => (j === i ? [to, e[1]] : e)));
              p.onEnd();
              return true;
            }}
          />
          {p.children(key, value, (nv) => write(entries.map((e, j) => (j === i ? [key, nv ?? p.empty] : e))))}
          <Button
            variant="ghost"
            size="sm"
            disabled={p.readOnly}
            aria-label={p.m.removeItem(i + 1)}
            onClick={() => {
              write(entries.filter((_, j) => j !== i));
              p.onEnd();
            }}
          >
            <Icon name="x" />
          </Button>
        </div>
      ))}
      <Button variant="ghost" size="sm" className="prop-add" disabled={p.readOnly} onClick={add}>
        <Icon name="plus" size="pill" />
        {p.m.addItem}
      </Button>
    </div>
  );
}
