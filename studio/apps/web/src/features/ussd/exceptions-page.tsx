// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { type Timestamp, timestampDate, timestampFromDate } from "@bufbuild/protobuf/wkt";
import { useLingui } from "@lingui/react";
import { type UssdException, UssdIdentityService } from "@plux/api";
import { Button, Field, Input, StatusPill, Textarea } from "@plux/ui";
import { Alert, AlertDescription, AlertTitle } from "@plux/ui/components/alert";
import { Checkbox } from "@plux/ui/components/checkbox";
import { Link, useParams } from "@tanstack/react-router";
import { type FormEvent, type ReactElement, useState } from "react";
import { DataTable, PageEmpty } from "../../components/page.tsx";
import { pageSize, splitList, useCan, useRpc } from "../admin/use-admin.ts";
import { Frame, PendingApproval, type Run, useChange, useUssdQuery } from "./parts.tsx";
import { type Target, TargetFields, useAppTarget } from "./route-fields.tsx";
import { ussdMessages } from "./ussd.messages.ts";

type Messages = ReturnType<typeof ussdMessages>;

/** What a session can verify (ADR-0127). */
const factors = ["sim", "pin", "inapp"] as const;

const factorName = (m: Messages, f: string): string =>
  f === "sim" ? m.factorSim : f === "pin" ? m.factorPin : f === "inapp" ? m.factorInapp : f;

function statePill(m: Messages, state: string): ReactElement {
  switch (state) {
    case "active":
      return <StatusPill status="warning" label={m.stateInForce} />;
    case "requested":
      return <StatusPill status="neutral" label={m.stateRequested} />;
    case "expired":
      return <StatusPill status="neutral" label={m.stateExpired} />;
    default:
      return <StatusPill status="neutral" label={m.stateRevoked} />;
  }
}

/**
 * The exceptions that let an app under the maximum profile act on USSD: listed with what they accept, requested with a
 * reason and an end date, and revoked. Approval and step-up are the server's (STU-142, USSD-026, ADR-0127).
 */
export function ExceptionsPage(): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const rpc = useRpc(UssdIdentityService);
  const canRequest = useCan("ussd.exceptions.request");
  const { apps, target, setChosen } = useAppTarget();
  const { run, error } = useChange();
  const [pending, setPending] = useState<string>();
  const [revoking, setRevoking] = useState<string>();
  const [round, setRound] = useState(0);
  const list = useUssdQuery(
    ["exceptions", target.appId, target.environment],
    () => rpc.listUssdExceptions({ ...target, page: { pageSize } }),
    target.appId !== "",
  );
  const org = (useParams({ strict: false }) as { org?: string }).org ?? "";
  const when = (t: Timestamp | undefined) => (t === undefined ? "" : timestampDate(t).toLocaleDateString());
  const rows = list.data?.exceptions ?? [];
  const current = rows.find((e) => e.id === revoking);
  const live = (e: UssdException) => e.state === "active" || e.state === "requested";
  return (
    <Frame
      id="ussd-exceptions"
      title={m.exceptionsTitle}
      caption={m.exceptionsCaption}
      loading={apps.isPending || (target.appId !== "" && list.isPending)}
      error={apps.error ?? list.error}
      saveError={error}
    >
      <Alert variant="destructive">
        <AlertTitle>{m.exceptionWarningTitle}</AlertTitle>
        {/* The variant's own red for running text is just under 4.5:1 on white. */}
        <AlertDescription className="text-foreground!">{m.exceptionWarningBody}</AlertDescription>
      </Alert>
      {pending !== undefined && <PendingApproval request={pending} />}
      {target.appId === "" ? (
        <PageEmpty text={m.noApps} />
      ) : (
        <>
          <div className="flex flex-wrap items-end gap-3">
            <TargetFields apps={apps.data?.apps ?? []} value={target} onChange={setChosen} />
          </div>
          <DataTable
            caption={m.exceptionsTitle}
            heads={[m.colFactors, m.colGuards, m.colState, m.colExpires, m.colApproval, m.colActions]}
            actions={true}
            empty={m.exceptionsEmpty}
            rows={rows.map((e) => ({
              key: e.id,
              cells: [
                <span key="f" className="flex flex-col">
                  {e.factors.map((f) => (
                    <span key={f}>{factorName(m, f)}</span>
                  ))}
                  {e.acceptUnknownSimSwap && <span>{m.unknownSwap}</span>}
                </span>,
                e.guards.length === 0 ? m.wholeApp : e.guards.join(", "),
                statePill(m, e.state),
                when(e.expiresAt),
                e.approvalRequestId === "" ? (
                  ""
                ) : (
                  <Link
                    key="a"
                    to="/o/$org/approvals/$requestId"
                    params={{ org, requestId: e.approvalRequestId } as never}
                    className="underline"
                  >
                    {m.pendingOpen}
                  </Link>
                ),
                <div key="x" className="flex justify-end">
                  <Button
                    size="sm"
                    variant="secondary"
                    disabled={!canRequest || !live(e)}
                    onClick={() => setRevoking(e.id)}
                  >
                    {m.exceptionRevoke}
                  </Button>
                </div>,
              ],
            }))}
          />
          {current !== undefined && live(current) && (
            <Revoke key={current.id} target={target} id={current.id} run={run} onClose={() => setRevoking(undefined)} />
          )}
          {canRequest && (
            <RequestForm
              key={`${target.appId}:${target.environment}:${round}`}
              target={target}
              run={run}
              onDone={(approval) => {
                setRound((n) => n + 1);
                setPending(approval === "" ? undefined : approval);
              }}
            />
          )}
        </>
      )}
    </Frame>
  );
}

function Revoke({
  target,
  id,
  run,
  onClose,
}: {
  readonly target: Target;
  readonly id: string;
  readonly run: Run;
  readonly onClose: () => void;
}): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const rpc = useRpc(UssdIdentityService);
  const [reason, setReason] = useState("");
  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (await run(() => rpc.revokeUssdException({ ...target, exceptionId: id, reason }))) {
      onClose();
    }
  };
  return (
    <form className="ussd-form flex flex-col gap-3" aria-label={m.revokeException} onSubmit={submit}>
      <Field label={m.exceptionRevokeReason}>
        <Input required={true} autoFocus={true} value={reason} onChange={(e) => setReason(e.target.value)} />
      </Field>
      <div className="flex gap-2">
        <Button type="submit" disabled={reason.trim() === ""}>
          {m.revokeException}
        </Button>
        <Button type="button" variant="ghost" onClick={onClose}>
          {m.cancel}
        </Button>
      </div>
    </form>
  );
}

function RequestForm({
  target,
  run,
  onDone,
}: {
  readonly target: Target;
  readonly run: Run;
  readonly onDone: (approval: string) => void;
}): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const rpc = useRpc(UssdIdentityService);
  const [chosen, setChosen] = useState<readonly string[]>([]);
  const [unknownSwap, setUnknownSwap] = useState(false);
  const [guards, setGuards] = useState("");
  const [reason, setReason] = useState("");
  const [end, setEnd] = useState("");
  const ready = chosen.length > 0 && reason.trim() !== "" && end !== "";
  const submit = async (event: FormEvent) => {
    event.preventDefault();
    let approval = "";
    const done = await run(async () => {
      const answer = await rpc.requestUssdException({
        ...target,
        channel: "ussd",
        factors: factors.filter((f) => chosen.includes(f)),
        acceptUnknownSimSwap: unknownSwap && chosen.includes("sim"),
        guards: splitList(guards),
        reason,
        // The exception holds through the whole of its last day.
        expiresAt: timestampFromDate(new Date(`${end}T23:59:59Z`)),
      });
      approval = answer.exception?.approvalRequestId ?? "";
    });
    if (done) {
      onDone(approval);
    }
  };
  return (
    <form className="ussd-form flex flex-col gap-3" aria-label={m.requestTitle} onSubmit={submit}>
      <h2 className="text-label font-medium">{m.requestTitle}</h2>
      <fieldset className="flex flex-col gap-1">
        <legend className="text-caption font-medium">{m.factorsGroup}</legend>
        {factors.map((f) => (
          <div key={f} className="flex items-center gap-2 text-sm">
            <Checkbox
              id={`ussd-factor-${f}`}
              checked={chosen.includes(f)}
              onCheckedChange={(v) => setChosen(v === true ? [...chosen, f] : chosen.filter((x) => x !== f))}
            />
            <label htmlFor={`ussd-factor-${f}`}>{factorName(m, f)}</label>
          </div>
        ))}
      </fieldset>
      {chosen.includes("sim") && (
        <div className="flex items-center gap-2 text-sm">
          <Checkbox id="ussd-unknown-swap" checked={unknownSwap} onCheckedChange={(v) => setUnknownSwap(v === true)} />
          <label htmlFor="ussd-unknown-swap">{m.unknownSwap}</label>
        </div>
      )}
      <Field label={m.guards}>
        <Input value={guards} onChange={(e) => setGuards(e.target.value)} />
      </Field>
      <Field label={m.reason}>
        <Textarea required={true} value={reason} onChange={(e) => setReason(e.target.value)} />
      </Field>
      <Field label={m.endDate}>
        <Input type="date" required={true} value={end} onChange={(e) => setEnd(e.target.value)} />
      </Field>
      <div>
        <Button type="submit" disabled={!ready}>
          {m.request}
        </Button>
      </div>
    </form>
  );
}
