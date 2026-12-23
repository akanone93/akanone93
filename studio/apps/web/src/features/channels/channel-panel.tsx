// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import type { ChannelClass } from "@plux/schema";
import { Button } from "@plux/ui";
import type { ReactElement } from "react";
import { FoldCard } from "../panels/fold.tsx";
import { uuidv7 } from "../plugin-canvas/screens.ts";
import { type ChannelMessages, channelMessages } from "./channels.messages.ts";
import { Commit, Toggle } from "./fields.tsx";
import {
  actionClass,
  BLOCKED_CODE,
  channelFixes,
  labelBudget,
  setSetting,
  textAlternative,
  toastAlternative,
  USSD,
  widgetClass,
} from "./model.ts";

/**
 * The channel section of an element or a step (STU-137, CHN-006): its class on USSD with the registry's reason, whether
 * the channel shows it, its short label against the screen's room, and its alternative.
 */

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const settingsOf = (holder: unknown): Obj => {
  const channels = isObj(holder) ? holder["channels"] : undefined;
  const ussd = isObj(channels) ? channels[USSD] : undefined;
  return isObj(ussd) ? ussd : {};
};

function ClassNote({ of, m }: { readonly of: ChannelClass | undefined; readonly m: ChannelMessages }) {
  if (of === undefined) {
    return null;
  }
  const names = { native: m.classNative, mapped: m.classMapped, silent: m.classSilent, blocked: m.classBlocked };
  return (
    <div className="flex flex-col gap-1 text-body">
      <span className="font-medium">{names[of.class]}</span>
      {of.mapping !== undefined && <span className="text-caption text-muted-foreground">{m.shownAs(of.mapping)}</span>}
      {of.reason !== undefined && <span className="text-caption text-muted-foreground">{of.reason}</span>}
    </div>
  );
}

/** A label or text form: a literal is edited here, with its room; a translation or expression in the JSON editor. */
function ChannelText(p: {
  readonly name: string;
  readonly value: unknown;
  readonly readOnly: boolean;
  readonly budget: boolean;
  readonly m: ChannelMessages;
  readonly onCommit: (text: string) => void;
}) {
  if (p.value !== undefined && typeof p.value !== "string") {
    return (
      <p className="text-caption text-muted-foreground">
        {p.name}: {p.m.bound}
      </p>
    );
  }
  const text = p.value ?? "";
  const b = labelBudget(text);
  return (
    <div className="flex flex-col gap-1">
      <Commit label={p.name} value={text} readOnly={p.readOnly} onCommit={p.onCommit} />
      {p.budget && (
        <span className="flex items-center gap-2 text-caption text-muted-foreground" data-over={b.used > b.limit}>
          <meter className="w-20" min={0} max={b.limit} value={Math.min(b.used, b.limit)} aria-label={p.name} />
          <span className={b.used > b.limit ? "text-danger" : undefined}>
            {b.unicode ? p.m.budgetUcs(b.used, b.limit) : p.m.budgetGsm(b.used, b.limit)}
          </span>
        </span>
      )}
    </div>
  );
}

/** The channel section of one selected widget; `edit` changes the node in its page. */
export function NodeChannelPanel(props: {
  readonly node: Obj;
  readonly canEdit: boolean;
  readonly edit: (change: (node: Obj) => void, field: string) => void;
}): ReactElement {
  const m = channelMessages(useLingui().i18n);
  const settings = settingsOf(props.node);
  const type = typeof props.node["type"] === "string" ? props.node["type"] : "";
  const set = (key: string, value: unknown) => props.edit((n) => setSetting(n, key, value), key);
  const alternative = settings["alternative"] !== undefined;
  return (
    <FoldCard id="channel" icon="device-mobile" title={m.section} bodyClassName="flex flex-col gap-2">
      <ClassNote of={widgetClass(type)} m={m} />
      <Toggle
        label={m.hide}
        checked={settings["hide"] === true}
        disabled={!props.canEdit}
        onChange={(v) => set("hide", v)}
      />
      <ChannelText
        name={m.label}
        value={settings["label"]}
        readOnly={!props.canEdit}
        budget
        m={m}
        onCommit={(t) => set("label", t)}
      />
      <ChannelText
        name={m.text}
        value={settings["text"]}
        readOnly={!props.canEdit}
        budget={false}
        m={m}
        onCommit={(t) => set("text", t)}
      />
      {alternative && <p className="text-caption text-muted-foreground">{m.hasAlternative}</p>}
      <Button
        size="sm"
        variant="secondary"
        disabled={!props.canEdit}
        onClick={() => set("alternative", alternative ? undefined : textAlternative(uuidv7(), m.alternativeText))}
      >
        {alternative ? m.removeAlternative : m.alternativeFix}
      </Button>
    </FoldCard>
  );
}

/** The channel settings of one action step; `apply` runs a recipe on the graph's document. */
export function StepChannelPanel(props: {
  readonly step: { readonly action: string };
  /** The steps of its graph and its place among them. */
  readonly steps: readonly unknown[];
  readonly index: number;
  readonly canEdit: boolean;
  readonly edit: (change: (step: Obj) => void) => void;
}): ReactElement {
  const m = channelMessages(useLingui().i18n);
  const settings = settingsOf(props.step);
  const of = actionClass(props.step.action);
  const alternative = settings["alternative"] !== undefined;
  // A toast can take the step's place under the same conditions as the Problems tab offers it.
  const fits = channelFixes(
    { code: BLOCKED_CODE, path: `/steps/${props.index}/action` },
    { steps: props.steps },
    { id: "", text: m.alternativeText },
  ).some((f) => f.kind === "alternative");
  return (
    <details className="text-body">
      <summary className="cursor-pointer text-caption text-muted-foreground">{m.section}</summary>
      <div className="mt-1 flex flex-col gap-2">
        <ClassNote of={of} m={m} />
        <Toggle
          label={m.hide}
          checked={settings["hide"] === true}
          disabled={!props.canEdit}
          onChange={(v) =>
            props.edit((s) => {
              setSetting(s, "alternative", undefined);
              setSetting(s, "hide", v);
            })
          }
        />
        {(alternative || fits) && (
          <Button
            size="sm"
            variant="secondary"
            disabled={!props.canEdit}
            onClick={() =>
              props.edit((s) =>
                setSetting(s, "alternative", alternative ? undefined : toastAlternative(m.alternativeText)),
              )
            }
          >
            {alternative ? m.removeAlternative : m.alternativeFix}
          </Button>
        )}
      </div>
    </details>
  );
}
