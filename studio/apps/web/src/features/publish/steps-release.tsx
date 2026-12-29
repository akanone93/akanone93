// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import type { VisualDiffJob } from "@plux/api";
import { Button, Field, Input, Select, StatusPill, Textarea } from "@plux/ui";
import { Link, useParams } from "@tanstack/react-router";
import { type ReactElement, useState } from "react";
import { StepUpDialog } from "../../components/dialogs/index.ts";
import { useEnvironments } from "../functions/use-functions.ts";
import { useStepUp } from "../security/use-security.ts";
import { evidenceMessages } from "./evidence.messages.ts";
import { JsonDiff, ScreenTiles } from "./evidence.tsx";
import { type PanelProps, visualDiffParked } from "./panel.ts";
import { publishMessages } from "./publish.messages.ts";
import { RolloutForm } from "./rollout-form.tsx";
import { firstShare, planFromJson, planToJson, validatePlan } from "./rollout-plan.ts";
import { useEvidence } from "./use-evidence.ts";

type Messages = ReturnType<typeof publishMessages>;

function diffTone(state: string) {
  return state === "succeeded" ? "success" : state === "failed" ? "danger" : "neutral";
}

function diffLabel(m: Messages, state: string): string {
  const labels: Record<string, string> = {
    queued: m.diffQueued,
    running: m.diffRunning,
    succeeded: m.diffSucceeded,
    failed: m.diffFailed,
  };
  return labels[state] ?? state;
}

/** Where a render of the visual diff is: its state, and why it is waiting or failed. */
function RenderStatus({ diff, current }: { diff: VisualDiffJob; current: boolean }): ReactElement {
  const m = publishMessages(useLingui().i18n);
  const e = evidenceMessages(useLingui().i18n);
  const waiting = current && (diff.state === "queued" || diff.state === "running");
  return (
    <>
      <StatusPill status={diffTone(diff.state)} label={diffLabel(m, diff.state)} />
      {waiting && <p className="text-body text-muted-foreground">{e.thumbQueued}</p>}
      {current && diff.state === "queued" && diff.error !== "" && (
        <p className="text-body text-muted-foreground">{m.diffRetrying(diff.error)}</p>
      )}
      {current && diff.state === "failed" && diff.error !== "" && (
        <p role="alert" className="text-body text-danger">
          {m.diffReason(diff.error)}
        </p>
      )}
    </>
  );
}

/**
 * Step 4: the server-side visual diff of the changed screens and the JSON diff of the changed documents; approvers need
 * the visual diff finished (GOV-023). While it is parked (`visualDiffParked`) the step says it is coming soon, offers no
 * render, and moves on without one; a finished render a request already has is still shown, one that is queued or
 * failed is not.
 */
export function DiffsPanel({ request, diff, editable, busy, api, run, pluginIds }: PanelProps): ReactElement {
  const m = publishMessages(useLingui().i18n);
  const e = evidenceMessages(useLingui().i18n);
  const evidence = useEvidence(request, pluginIds);
  const current = diff !== undefined && diff.contentHash === request.contentHash;
  const finished = visualDiffParked || (current && diff.state === "succeeded");
  const again = !visualDiffParked && (!current || diff.state === "failed");
  return (
    <div className="flex flex-col gap-3">
      {visualDiffParked && <p className="text-body text-muted-foreground">{m.diffComingSoon}</p>}
      {!visualDiffParked && diff === undefined && <p className="text-body text-muted-foreground">{m.diffNone}</p>}
      {diff !== undefined && (!visualDiffParked || diff.state === "succeeded") && (
        <RenderStatus diff={diff} current={current} />
      )}
      <ul className="flex flex-col gap-3">
        {diff?.screens.map((s) => (
          <li key={`${s.pluginKey}/${s.screen}/${s.device}`} className="flex flex-col gap-1">
            <div className="flex items-center gap-3 text-body">
              <span>{m.diffScreen(s.pluginKey, s.screen, s.device)}</span>
              <span className="text-muted-foreground">
                {s.beforeSha256 === "" ? m.diffNew : s.changed ? m.diffChanged : m.diffSame}
              </span>
            </div>
            <ScreenTiles screen={s} appId={request.appId} requestId={request.id} />
          </li>
        ))}
      </ul>
      {evidence.data !== undefined && <JsonDiff evidence={evidence.data} />}
      {evidence.isError && (
        <p role="alert" className="text-body text-danger">
          {e.failed}
        </p>
      )}
      {editable && (
        <div className="flex gap-2">
          {again && (
            <Button disabled={busy} onClick={() => run(() => api.requestDiff())}>
              {m.requestDiff}
            </Button>
          )}
          {finished && (
            <Button disabled={busy} onClick={() => run(() => api.advance())}>
              {m.continue}
            </Button>
          )}
        </div>
      )}
    </div>
  );
}

/** Step 5: the human notes and the optional label next to the automatic changelog (REL-081). */
export function ChangelogPanel({ request, editable, busy, api, run }: PanelProps): ReactElement {
  const m = publishMessages(useLingui().i18n);
  const [notes, setNotes] = useState(request.changelogNotes);
  const [label, setLabel] = useState(request.label);
  return (
    <div className="flex flex-col gap-3">
      <Field label={m.notes}>
        <Textarea value={notes} readOnly={!editable} onChange={(e) => setNotes(e.target.value)} />
      </Field>
      <Field label={m.label}>
        <Input value={label} readOnly={!editable} onChange={(e) => setLabel(e.target.value)} />
      </Field>
      {editable && (
        <div>
          <Button
            disabled={busy}
            onClick={() => run(() => api.advance({ case: "changelog", value: { notes, label } }))}
          >
            {m.continue}
          </Button>
        </div>
      )}
    </div>
  );
}

/**
 * Step 6: the environment, picked by its name, and the channel; the build is promoted unchanged (REL-004). The
 * server checks the release against the chosen environment when the step completes (STU-100).
 */
export function TargetPanel({ request, editable, busy, api, run }: PanelProps): ReactElement {
  const m = publishMessages(useLingui().i18n);
  const [channel, setChannel] = useState(request.channel);
  const [target, setTarget] = useState(request.environmentId);
  const environments = useEnvironments(request.appId);
  const list = environments.data?.environments ?? [];
  const environment = list.find((e) => e.id === request.environmentId);
  const named = environment?.name || environment?.key;
  return (
    <div className="flex flex-col gap-3">
      {editable && list.length > 0 ? (
        <Field label={m.environment}>
          <Select
            options={list.map((e) => ({ value: e.id, label: e.name || e.key }))}
            value={target}
            onValueChange={setTarget}
          />
        </Field>
      ) : (
        <p className="text-body">
          {m.environment}: {named ?? <span className="font-mono">{request.environmentId}</span>}
        </p>
      )}
      <Field label={m.channel}>
        <Input value={channel} readOnly={!editable} onChange={(e) => setChannel(e.target.value)} />
      </Field>
      <p className="font-mono text-body text-muted-foreground">{m.hash(request.contentHash.slice(0, 12))}</p>
      {editable && (
        <div>
          <Button
            disabled={busy || channel.trim() === ""}
            onClick={() =>
              run(() =>
                api.advance({
                  case: "target",
                  value: { environmentId: target, channel: channel.trim() },
                }),
              )
            }
          >
            {m.continue}
          </Button>
        </div>
      )}
    </div>
  );
}

/** Step 7: policies decide who approves; the approval is bound to the content hash (GOV-022). */
export function ApprovalPanel({ request, editable, busy, api, run }: PanelProps): ReactElement {
  const m = publishMessages(useLingui().i18n);
  const waiting = request.hold === "awaiting_approval";
  const approved = request.approvedHash !== "";
  const note =
    request.state === "rejected" ? m.approvalRejected : request.state === "expired" ? m.approvalExpired : undefined;
  return (
    <div className="flex flex-col gap-3">
      {waiting && <StatusPill status="warning" label={m.holdAwaiting} />}
      {editable && !waiting && !approved && <p className="text-body text-muted-foreground">{m.approvalExplained}</p>}
      {waiting && <p className="text-body text-muted-foreground">{m.approvalWaiting}</p>}
      {approved && <p className="text-body">{m.approvalDone(request.approvedHash.slice(0, 12))}</p>}
      {note !== undefined && (
        <p role="alert" className="text-body text-danger">
          {note}
        </p>
      )}
      {editable && !waiting && !approved && (
        <div>
          <Button disabled={busy} onClick={() => run(() => api.requestApproval())}>
            {m.requestApproval}
          </Button>
        </div>
      )}
    </div>
  );
}

/** Step 8: stages, schedule and health gates as a typed form, checked against the bounds the rollout service enforces (REL-050 to REL-053). */
export function RolloutPanel({ request, editable, busy, api, run }: PanelProps): ReactElement {
  const m = publishMessages(useLingui().i18n);
  const [plan, setPlan] = useState(() => planFromJson(request.rolloutPlan));
  const issues = validatePlan(plan);
  return (
    <div className="flex flex-col gap-3">
      <RolloutForm plan={plan} issues={issues} editable={editable} onChange={setPlan} />
      {editable && (
        <div>
          <Button
            disabled={busy || issues.length > 0}
            onClick={() => run(() => api.advance({ case: "rollout", value: { plan: planToJson(plan) } }))}
          >
            {m.continue}
          </Button>
        </div>
      )}
    </div>
  );
}

/** Where the release goes, or went: its environment and channel, and the ways on from a finished release. */
function ReleaseTarget({ request }: { readonly request: PanelProps["request"] }): ReactElement {
  const m = publishMessages(useLingui().i18n);
  const { org } = useParams({ strict: false }) as { org: string };
  const environment = useEnvironments(request.appId).data?.environments.find((e) => e.id === request.environmentId);
  const names = {
    environment: environment?.name || environment?.key || request.environmentId,
    channel: request.channel,
  };
  const share = firstShare(planFromJson(request.rolloutPlan));
  if (request.state !== "released") {
    return (
      <p className="text-body">
        {share === undefined ? m.releasesTo(names) : m.rollsOutTo({ ...names, share: String(share) })}
      </p>
    );
  }
  const sequence = String(request.releaseSequence);
  return (
    <>
      <p className="text-body">
        {share === undefined
          ? m.releasedAs({ sequence, ...names })
          : m.rollingOutAs({ sequence, ...names, share: String(share) })}
      </p>
      <Link
        to="/o/$org/apps/$app/releases"
        params={{ org, app: request.appId } as never}
        search={{ env: environment?.key, channel: request.channel } as never}
        className="self-start text-body underline"
      >
        {m.openReleases}
      </Link>
    </>
  );
}

/** Step 9: the release itself; the WebAuthn step-up D3 comes first and a cancelled dialog sends nothing (SEC-103). */
export function ReleasePanel({ request, editable, busy, api, run }: PanelProps): ReactElement {
  const m = publishMessages(useLingui().i18n);
  const stepUp = useStepUp();
  const [challenge, setChallenge] = useState<{ requestId: string; options: CredentialRequestOptions }>();
  const [failed, setFailed] = useState(false);
  const begin = () => {
    setFailed(false);
    stepUp.begin().then(setChallenge, () => setFailed(true));
  };
  return (
    <div className="flex flex-col gap-3">
      {(request.state === "released" || request.state === "release") && <ReleaseTarget request={request} />}
      {failed && (
        <p role="alert" className="text-body text-danger">
          {m.stepUpFailed}
        </p>
      )}
      {editable && request.state === "release" && (
        <div>
          <Button disabled={busy} onClick={begin}>
            {m.release}
          </Button>
        </div>
      )}
      {challenge !== undefined && (
        <StepUpDialog
          open
          onOpenChange={(o) => !o && setChallenge(undefined)}
          options={challenge.options}
          onAssertion={(credential) =>
            run(async () => {
              await stepUp.complete(challenge.requestId, credential);
              await api.complete();
            })
          }
        />
      )}
    </div>
  );
}
