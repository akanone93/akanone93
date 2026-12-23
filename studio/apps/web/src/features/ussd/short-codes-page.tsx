// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { timestampDate } from "@bufbuild/protobuf/wkt";
import { useLingui } from "@lingui/react";
import { type ShortCode, ShortCodeState, UssdAdapterService, UssdService } from "@plux/api";
import { AlertDialog, Button, Field, Input, Select, StatusPill } from "@plux/ui";
import { Alert, AlertDescription, AlertTitle } from "@plux/ui/components/alert";
import { Link, useParams } from "@tanstack/react-router";
import { type FormEvent, type ReactElement, useState } from "react";
import { DataTable } from "../../components/page.tsx";
import { useCurrentUser } from "../../lib/use-current-user.ts";
import { CreateForm } from "../admin/parts.tsx";
import { pageSize, useCan, useOrgId, useRpc } from "../admin/use-admin.ts";
import { Frame, type Run, useChange, useUssdQuery } from "./parts.tsx";
import { codeState, proofName } from "./states.ts";
import { ussdMessages } from "./ussd.messages.ts";

/**
 * The short codes of the organisation: registered, proven by a dial or by the operator, approved by an installation
 * administrator, and connected to one provider (STU-140, USSD-010, USSD-012).
 */
export function ShortCodesPage(): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const orgId = useOrgId();
  const org = (useParams({ strict: false }) as { org?: string }).org ?? "";
  const ussd = useRpc(UssdService);
  const adapters = useRpc(UssdAdapterService);
  const canManage = useCan("ussd.shortcodes.manage");
  const canSwitch = useCan("ussd.adapters.manage");
  const installationAdmin = useCurrentUser().data?.installationAdmin === true;
  const { run, error } = useChange();
  const codes = useUssdQuery(["codes", orgId], () => ussd.listShortCodes({ orgId, page: { pageSize } }));
  const connections = useUssdQuery(["adapters", orgId], () => adapters.listUssdAdapters({ orgId, page: { pageSize } }));
  const [dial, setDial] = useState<{ dial: string; expires: string }>();
  const [panel, setPanel] = useState<{ kind: "switch" | "confirm"; code: string }>();
  const [pending, setPending] = useState<string>();
  const list = codes.data?.shortCodes ?? [];
  const providers = connections.data?.adapters ?? [];
  const chosen = list.find((c) => c.id === panel?.code);
  const prove = (c: ShortCode) =>
    run(async () => {
      const answer = await ussd.startShortCodeProof({ shortCodeId: c.id });
      setDial({
        dial: answer.dial,
        expires: answer.expiresAt === undefined ? "" : timestampDate(answer.expiresAt).toLocaleString(),
      });
    });
  return (
    <Frame
      id="ussd-codes"
      title={m.codesTitle}
      caption={m.codesCaption}
      loading={codes.isPending}
      error={codes.error ?? connections.error}
      saveError={error}
    >
      {dial !== undefined && (
        <Alert role="status">
          <AlertTitle>{m.startProof}</AlertTitle>
          <AlertDescription>{m.dialThis(dial.dial, dial.expires)}</AlertDescription>
          <Button size="sm" variant="secondary" onClick={() => void codes.refetch()}>
            {m.reload}
          </Button>
        </Alert>
      )}
      {pending !== undefined && (
        <Alert role="status">
          <AlertTitle>{m.pendingTitle}</AlertTitle>
          <AlertDescription>
            {m.pendingBody}{" "}
            <Link to="/o/$org/approvals/$requestId" params={{ org, requestId: pending } as never} className="underline">
              {m.pendingOpen}
            </Link>
          </AlertDescription>
        </Alert>
      )}
      <DataTable
        caption={m.codesTitle}
        heads={[m.colCode, m.colCountry, m.colState, m.colProof, m.colProvider, m.colActions]}
        actions={true}
        empty={m.codesEmpty}
        rows={list.map((c) => {
          const state = codeState(m, c.state);
          return {
            key: c.id,
            cells: [
              <span key="c" className="font-mono">
                {c.code}
              </span>,
              c.country,
              <span key="s" className="flex flex-col items-start gap-1">
                <StatusPill status={state.status} label={state.label} />
                {c.state === ShortCodeState.REFUSED && c.decisionNote !== "" && (
                  <span className="text-caption text-muted-foreground">{m.decisionNote(c.decisionNote)}</span>
                )}
              </span>,
              proofName(m, c.proof),
              providers.find((a) => a.id === c.adapterId)?.name ?? m.providerNone,
              <div key="a" className="flex flex-wrap justify-end gap-2">
                <Link
                  to="/o/$org/ussd/codes/$code"
                  params={{ org, code: c.id }}
                  className="self-center font-medium underline underline-offset-4"
                >
                  {m.routesLink}
                </Link>
                {c.state === ShortCodeState.UNPROVEN && (
                  <>
                    <Button size="sm" variant="secondary" disabled={!canManage} onClick={() => void prove(c)}>
                      {m.startProof}
                    </Button>
                    {installationAdmin && (
                      <Button size="sm" variant="secondary" onClick={() => setPanel({ kind: "confirm", code: c.id })}>
                        {m.confirmOperator}
                      </Button>
                    )}
                  </>
                )}
                {c.state !== ShortCodeState.REFUSED && (
                  <Button
                    size="sm"
                    variant="secondary"
                    disabled={!canSwitch}
                    onClick={() => setPanel({ kind: "switch", code: c.id })}
                  >
                    {m.switchProvider}
                  </Button>
                )}
                <AlertDialog
                  title={m.releaseTitle(c.code)}
                  description={m.releaseBody}
                  labels={{ cancel: m.cancel, confirm: m.release }}
                  trigger={
                    <Button size="sm" variant="ghost" disabled={!canManage}>
                      {m.release}
                    </Button>
                  }
                  onConfirm={() => void run(() => ussd.releaseShortCode({ shortCodeId: c.id }))}
                />
              </div>,
            ],
          };
        })}
      />
      {chosen !== undefined && panel?.kind === "switch" && (
        <SwitchForm
          key={chosen.id}
          code={chosen}
          providers={providers.map((a) => ({ value: a.id, label: a.name }))}
          run={run}
          onDone={(approval) => {
            setPanel(undefined);
            setPending(approval === "" ? undefined : approval);
          }}
          onCancel={() => setPanel(undefined)}
        />
      )}
      {chosen !== undefined && panel?.kind === "confirm" && (
        <CreateForm
          key={chosen.id}
          fields={[{ name: "reference", label: m.reference, required: true }]}
          submit={m.confirm}
          disabled={false}
          deniedReason={m.noPermission}
          onSubmit={async (v) => {
            const done = await run(() => ussd.confirmShortCode({ shortCodeId: chosen.id, reference: v("reference") }));
            if (done) {
              setPanel(undefined);
            }
            return done;
          }}
        />
      )}
      <CreateForm
        fields={[
          { name: "code", label: m.codeField, required: true },
          { name: "country", label: m.countryField, required: true },
          { name: "description", label: m.descriptionField },
        ]}
        submit={m.register}
        disabled={!canManage}
        deniedReason={m.noPermission}
        onSubmit={(v) =>
          run(() =>
            ussd.registerShortCode({
              orgId,
              code: v("code").trim(),
              country: v("country").trim().toUpperCase(),
              description: v("description"),
            }),
          )
        }
      />
    </Frame>
  );
}

/** Moves a code to another connection; a change of a live code may wait for an approval (USSD-010). */
function SwitchForm({
  code,
  providers,
  run,
  onDone,
  onCancel,
}: {
  readonly code: ShortCode;
  readonly providers: readonly { value: string; label: string }[];
  readonly run: Run;
  readonly onDone: (approval: string) => void;
  readonly onCancel: () => void;
}): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const adapters = useRpc(UssdAdapterService);
  const [adapterId, setAdapterId] = useState(code.adapterId);
  const [reason, setReason] = useState("");
  const send = async (event: FormEvent) => {
    event.preventDefault();
    let approval = "";
    const done = await run(async () => {
      const answer = await adapters.switchShortCodeAdapter({ shortCodeId: code.id, adapterId, reason });
      approval = answer.pendingApprovalId;
    });
    if (done) {
      onDone(approval);
    }
  };
  return (
    <form className="flex flex-wrap items-end gap-3" onSubmit={send} aria-label={m.switchProvider}>
      <Field label={m.colProvider}>
        <Select label={m.colProvider} options={[...providers]} value={adapterId} onValueChange={setAdapterId} />
      </Field>
      <Field label={m.switchReason}>
        <Input value={reason} required={code.adapterId !== ""} onChange={(e) => setReason(e.target.value)} />
      </Field>
      <Button type="submit" disabled={adapterId === "" || adapterId === code.adapterId}>
        {m.switchProvider}
      </Button>
      <Button type="button" variant="ghost" onClick={onCancel}>
        {m.cancel}
      </Button>
    </form>
  );
}
