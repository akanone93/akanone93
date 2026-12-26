// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { Button, Dialog, Field, Input, Select } from "@plux/ui";
import { type ReactElement, useState } from "react";
import { type FlowUse, flowKeyProblem } from "./flow-model.ts";
import { flowsMessages } from "./flows.messages.ts";

/**
 * Asks for a flow's name, checked as the server checks it, and for a new one what it is for. `onConfirm` resolves why
 * nothing was written, which stays in the open dialog with what was typed, or undefined once it is done.
 */
export function FlowDialog(props: {
  /** The name of the flow to rename; undefined for a new one. */
  readonly renaming?: string | undefined;
  /** What a new flow is for unless the person says otherwise. */
  readonly use?: FlowUse;
  /** The names the plugin's other action graphs have. */
  readonly taken: readonly string[];
  readonly onConfirm: (key: string, use: FlowUse) => Promise<string | undefined>;
  readonly onClose: () => void;
}): ReactElement {
  const m = flowsMessages(useLingui().i18n);
  const { renaming } = props;
  const [key, setKey] = useState(renaming ?? "");
  const [use, setUse] = useState<FlowUse>(props.use ?? "flow");
  const [busy, setBusy] = useState(false);
  const [refused, setRefused] = useState<string | undefined>(undefined);
  const problem = key === "" || key === renaming ? undefined : flowKeyProblem(key, props.taken);
  const ready = key !== "" && key !== renaming && problem === undefined && !busy;
  const confirm = async () => {
    setBusy(true);
    setRefused(await props.onConfirm(key, use));
    setBusy(false);
  };
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) {
          props.onClose();
        }
      }}
      title={renaming === undefined ? m.newFlow : m.rename(renaming)}
      labels={{ close: m.close }}
      icon="flow-arrow"
    >
      <form
        className="flex flex-col gap-4"
        onSubmit={(e) => {
          e.preventDefault();
          if (ready) {
            void confirm();
          }
        }}
      >
        <Field
          label={m.name}
          description={renaming === undefined ? m.nameHelp : m.renameHelp}
          error={problem === undefined ? undefined : problem === "form" ? m.nameForm : m.nameTaken(key)}
        >
          <Input
            value={key}
            dir="ltr"
            autoComplete="off"
            spellCheck={false}
            onChange={(e) => setKey(e.currentTarget.value)}
          />
        </Field>
        {renaming === undefined && (
          <Field label={m.use} description={use === "guard" ? m.guardHelp : m.stepsHelp}>
            <Select
              label={m.use}
              value={use}
              options={[
                { value: "flow", label: m.steps },
                { value: "guard", label: m.guard },
              ]}
              onValueChange={(v) => setUse(v === "guard" ? "guard" : "flow")}
            />
          </Field>
        )}
        {refused !== undefined && (
          <p role="alert" className="text-body text-destructive">
            {refused}
          </p>
        )}
        <div className="flex flex-wrap justify-end gap-2">
          <Button type="button" variant="ghost" onClick={props.onClose}>
            {m.cancel}
          </Button>
          <Button type="submit" variant="primary" disabled={!ready}>
            {renaming === undefined ? m.create : m.renameAction}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}
