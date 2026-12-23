// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { type Rollout, RolloutState } from "@plux/api";
import { Button, Field, Input } from "@plux/ui";
import { type ReactElement, useState } from "react";
import { withReason } from "../../components/refusal.tsx";
import { useGuarded } from "./guarded.tsx";
import { releasesMessages } from "./releases.messages.ts";
import { useReleaseActions } from "./use-releases.ts";

/** D44: pause, resume, advance and reschedule act at once; D45 abort is destructive and goes through the step-up D3 (SEC-103). */
export function RolloutControls({
  app,
  rollout,
  allowed,
}: {
  readonly app: string;
  readonly rollout: Rollout;
  readonly allowed: boolean;
}): ReactElement {
  const m = releasesMessages(useLingui().i18n);
  const actions = useReleaseActions(app);
  const { guard, dialog, failed, error: guardError } = useGuarded();
  const [end, setEnd] = useState("");
  const [error, setError] = useState<unknown>();
  // The controls whose call is not answered yet: a second click of a double click would move the rollout again.
  const [running, setRunning] = useState<readonly string[]>([]);
  const run = (control: string, call: () => Promise<unknown>) => {
    setError(undefined);
    setRunning((now) => [...now, control]);
    call()
      .catch(setError)
      .finally(() => setRunning((now) => now.filter((c) => c !== control)));
  };
  const open = rollout.state === RolloutState.ACTIVE || rollout.state === RolloutState.PAUSED;
  const moving = rollout.state === RolloutState.ACTIVE;
  const onLastStage = rollout.stageIndex + 1 >= rollout.stages.length;
  const end2 = end === "" ? undefined : new Date(end);
  return (
    <section className="flex flex-col gap-3" aria-label={m.controls}>
      <h3 className="text-heading">{m.controls}</h3>
      <div className="flex flex-wrap gap-2">
        <Button
          variant="secondary"
          disabled={!allowed || !moving || running.includes("pause")}
          onClick={() => run("pause", () => actions.pause(rollout.id))}
        >
          {m.pause}
        </Button>
        <Button
          variant="secondary"
          disabled={!allowed || rollout.state !== RolloutState.PAUSED || running.includes("resume")}
          onClick={() => run("resume", () => actions.resume(rollout.id))}
        >
          {m.resume}
        </Button>
        <Button
          variant="secondary"
          disabled={!allowed || !moving || onLastStage || running.includes("advance")}
          onClick={() => run("advance", () => actions.advance(rollout.id))}
        >
          {m.advance}
        </Button>
      </div>
      <div className="flex flex-wrap items-end gap-2">
        <Field label={m.endLabel}>
          <Input type="datetime-local" value={end} onChange={(e) => setEnd(e.target.value)} />
        </Field>
        <Button
          variant="secondary"
          disabled={!allowed || !open || end2 === undefined || Number.isNaN(end2.getTime()) || running.includes("end")}
          onClick={() => run("end", () => actions.reschedule(rollout.id, end2))}
        >
          {m.reschedule}
        </Button>
        <Button
          variant="ghost"
          disabled={!allowed || !open || running.includes("end")}
          onClick={() => run("end", () => actions.reschedule(rollout.id, undefined))}
        >
          {m.clearEnd}
        </Button>
      </div>
      <div className="flex flex-col gap-1">
        <Button variant="danger" disabled={!allowed || !open} onClick={() => guard(() => actions.abort(rollout.id))}>
          {m.abort}
        </Button>
        <p className="text-caption text-muted-foreground">{m.abortHint}</p>
      </div>
      {(error !== undefined || failed) && (
        <p role="alert" className="text-body text-danger">
          {withReason(m.actionFailed, error ?? guardError)}
        </p>
      )}
      {dialog}
    </section>
  );
}
