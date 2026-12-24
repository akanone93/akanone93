// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { type Diagnostic, type SimulatedScreen, SimulatedScreenKind } from "@plux/api";
import { Icon } from "@plux/ui";
import { Alert, AlertDescription } from "@plux/ui/components/alert";
import { Button } from "@plux/ui/components/button";
import type { ReactElement } from "react";
import { type SimulatorMessages, simulatorMessages } from "./simulator.messages.ts";

/** Selects a node on the canvas; undefined when the node is not on it. */
export type NodeAction = (nodeId: string) => (() => void) | undefined;

const encodingName = (encoding: string, m: SimulatorMessages) => (encoding === "ucs2" ? m.unicode : m.gsm);

/** What the screen takes of the operator's room (USSD-016). Too much is said in words, not by the colour alone. */
export function BudgetMeter({ screen }: { readonly screen: SimulatedScreen }): ReactElement {
  const m = simulatorMessages(useLingui().i18n);
  const { characters: used, charactersAllowed: allowed } = screen;
  const over = used > allowed;
  return (
    <div className="flex flex-col gap-1 text-caption text-muted-foreground" data-over={over}>
      <span className="flex items-center gap-2">
        <meter className="w-20" min={0} max={allowed} value={Math.min(used, allowed)} aria-label={m.budget} />
        <span className={over ? "text-danger" : undefined}>
          {m.used(used, allowed, encodingName(screen.encoding, m))}
        </span>
      </span>
      {over && <span className="font-medium text-danger">{m.over(used - allowed)}</span>}
      {(screen.part > 0 || screen.more) && <span>{m.part(screen.part + 1)}</span>}
    </div>
  );
}

function LeftOut({ screen, nodeAction }: { readonly screen: SimulatedScreen; readonly nodeAction: NodeAction }) {
  const m = simulatorMessages(useLingui().i18n);
  if (screen.leftOut.length === 0) {
    return null;
  }
  return (
    <section aria-label={m.leftOut} className="flex flex-col gap-1">
      <h3 className="text-label">{m.leftOut}</h3>
      <ul className="flex flex-col gap-1 text-caption text-muted-foreground">
        {screen.leftOut.map((l) => {
          const name = l.element === "" ? m.component : l.element;
          const show = nodeAction(l.nodeId);
          return (
            <li key={`${l.nodeId}:${l.reason}`}>
              {show === undefined ? (
                <span className="font-medium">{name}</span>
              ) : (
                <Button variant="link" size="xs" aria-label={m.show(name)} onClick={show}>
                  {name}
                </Button>
              )}
              {": "}
              {m.reasons[l.reason] ?? l.reason}
              {l.detail !== "" && <span className="block">{l.detail}</span>}
            </li>
          );
        })}
      </ul>
    </section>
  );
}

/** The actions that ran in the step, as the server recorded them: a sensitive value arrives redacted (ACT-031). */
function Traces({ screen }: { readonly screen: SimulatedScreen }) {
  const m = simulatorMessages(useLingui().i18n);
  const steps = screen.traces.flatMap((t, run) =>
    t.steps.map((s) => ({ ...s, key: `${run}:${t.graphId}:${s.stepId}` })),
  );
  if (steps.length === 0) {
    return null;
  }
  return (
    <details className="text-caption">
      <summary>{m.traces}</summary>
      <ul className="flex flex-col gap-1 pt-1 font-mono text-tag">
        {steps.map((s) => (
          <li key={s.key}>
            {[s.stepId, s.action, s.status, s.errorCode, s.note].filter((x) => x !== "").join(" · ")}
            {Object.keys(s.inputs).length > 0 && (
              <pre className="overflow-auto rounded-sm bg-muted p-1">
                {Object.entries(s.inputs)
                  .map(([name, value]) => `${name}: ${value}`)
                  .join("\n")}
              </pre>
            )}
          </li>
        ))}
      </ul>
    </details>
  );
}

/** What a developer wants to know about the screen: its page, its room, the PIN notice and what is missing from it. */
export function ScreenFacts({
  screen,
  nodeAction,
}: {
  readonly screen: SimulatedScreen;
  readonly nodeAction: NodeAction;
}): ReactElement {
  const m = simulatorMessages(useLingui().i18n);
  return (
    <div className="flex flex-col gap-3">
      {screen.kind === SimulatedScreenKind.SECRET && (
        <Alert role="note">
          <Icon name="eye" size="pill" />
          <AlertDescription>{m.visible}</AlertDescription>
        </Alert>
      )}
      <BudgetMeter screen={screen} />
      {screen.pageKey !== "" && (
        <p className="text-caption text-muted-foreground">{m.page(`${screen.pluginKey}/${screen.pageKey}`)}</p>
      )}
      <LeftOut screen={screen} nodeAction={nodeAction} />
      {screen.problems.length > 0 && (
        <p className="text-caption">
          {m.problems}: <span className="font-mono">{screen.problems.join(", ")}</span>
        </p>
      )}
      <Traces screen={screen} />
    </div>
  );
}

/** Why the draft cannot be played: the errors of its compilation. */
export function DraftErrors({ diagnostics }: { readonly diagnostics: readonly Diagnostic[] }): ReactElement {
  const m = simulatorMessages(useLingui().i18n);
  return (
    <div role="alert" className="flex flex-col gap-1 text-caption">
      <p className="font-medium">{m.invalid}</p>
      <ul className="flex flex-col gap-1">
        {diagnostics.map((d) => (
          <li key={`${d.code}:${d.location?.file ?? ""}:${d.location?.path ?? ""}:${d.message}`}>
            <span className="font-mono">{d.code}</span> {d.message}
          </li>
        ))}
      </ul>
    </div>
  );
}
