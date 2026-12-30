// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { Input } from "@plux/ui/components/input";
import { Switch } from "@plux/ui/components/switch";
import type { ReactElement } from "react";

/** A text field that commits on blur or Enter, so one typed value is one undo step. */
export function Commit(p: {
  readonly label: string;
  readonly value: string;
  readonly readOnly: boolean;
  readonly onCommit: (text: string) => void;
}): ReactElement {
  return (
    <Input
      key={p.value}
      aria-label={p.label}
      placeholder={p.label}
      defaultValue={p.value}
      readOnly={p.readOnly}
      onBlur={(e) => {
        if (e.target.value !== p.value) {
          p.onCommit(e.target.value);
        }
      }}
      onKeyDown={(e) => {
        if (e.key === "Enter") {
          e.currentTarget.blur();
        }
      }}
    />
  );
}

export function Toggle(p: {
  readonly label: string;
  readonly checked: boolean;
  readonly disabled: boolean;
  readonly onChange: (checked: boolean) => void;
}): ReactElement {
  return (
    <div className="flex items-center justify-between gap-2 text-body">
      <span>{p.label}</span>
      <Switch size="sm" aria-label={p.label} checked={p.checked} disabled={p.disabled} onCheckedChange={p.onChange} />
    </div>
  );
}
