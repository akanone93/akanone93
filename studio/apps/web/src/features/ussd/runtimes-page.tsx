// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { type Timestamp, timestampDate } from "@bufbuild/protobuf/wkt";
import { useLingui } from "@lingui/react";
import {
  type App,
  AppService,
  RuntimeKeyBackend,
  type ServerRuntime,
  ServerRuntimeService,
  ServerRuntimeStatus,
} from "@plux/api";
import { AlertDialog, Button, Field, Input, StatusPill, Textarea } from "@plux/ui";
import { Checkbox } from "@plux/ui/components/checkbox";
import { type FormEvent, type ReactElement, useState } from "react";
import { DataTable } from "../../components/page.tsx";
import { pageSize, useOrgId, useRpc } from "../admin/use-admin.ts";
import { Frame, type Run, useChange, useUssdQuery } from "./parts.tsx";
import { ussdMessages } from "./ussd.messages.ts";

interface Scope {
  readonly orgId: string;
  readonly appId: string;
}

/**
 * The server runtimes of the installation, for an installation administrator: enrolled from the request the ussd role
 * prints, scoped to apps of this organisation, rotated and revoked. The session asks for the security key when the
 * server wants a fresh confirmation (STU-144, USSD-031).
 */
export function RuntimesPage(): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const orgId = useOrgId();
  const rpc = useRpc(ServerRuntimeService);
  const appService = useRpc(AppService);
  const { run, error } = useChange();
  const runtimes = useUssdQuery(["runtimes", orgId], () => rpc.listServerRuntimes({ page: { pageSize } }));
  const apps = useUssdQuery(["apps", orgId], () => appService.listApps({ organizationId: orgId, page: { pageSize } }));
  const [open, setOpen] = useState<string>();
  const list = runtimes.data?.serverRuntimes ?? [];
  const current = list.find((r) => r.id === open);
  const when = (t: Timestamp | undefined) => (t === undefined ? m.never : timestampDate(t).toLocaleString());
  return (
    <Frame
      id="ussd-runtimes"
      title={m.runtimesTitle}
      caption={m.runtimesCaption}
      loading={runtimes.isPending || apps.isPending}
      error={runtimes.error ?? apps.error}
      saveError={error}
    >
      <DataTable
        caption={m.runtimesTitle}
        heads={[m.colName, m.colStatus, m.colLastSeen, m.colActions]}
        actions={true}
        empty={m.runtimesEmpty}
        rows={list.map((r) => ({
          key: r.id,
          cells: [
            r.name,
            r.status === ServerRuntimeStatus.ACTIVE ? (
              <StatusPill key="s" status="success" label={m.active} />
            ) : (
              <StatusPill key="s" status="danger" label={m.revoked} />
            ),
            when(r.lastSeenAt),
            <div key="a" className="flex justify-end">
              <Button size="sm" variant="secondary" aria-pressed={open === r.id} onClick={() => setOpen(r.id)}>
                {m.details}
              </Button>
            </div>,
          ],
        }))}
      />
      {current !== undefined && (
        <Details key={current.id} runtime={current} apps={apps.data?.apps ?? []} run={run} when={when} />
      )}
      <Enrol apps={apps.data?.apps ?? []} run={run} />
    </Frame>
  );
}

/** The apps of this organisation a runtime may serve. */
function AppScopes({
  id,
  apps,
  chosen,
  onChange,
}: {
  readonly id: string;
  readonly apps: readonly App[];
  readonly chosen: readonly string[];
  readonly onChange: (next: string[]) => void;
}): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  return (
    <fieldset className="flex flex-col gap-2">
      <legend className="text-label font-medium">{m.scopes}</legend>
      {apps.map((a) => (
        <div key={a.id} className="flex items-center gap-2 text-sm">
          <Checkbox
            id={`${id}-${a.id}`}
            checked={chosen.includes(a.id)}
            onCheckedChange={(v) => onChange(v === true ? [...chosen, a.id] : chosen.filter((x) => x !== a.id))}
          />
          <label htmlFor={`${id}-${a.id}`}>{a.name}</label>
        </div>
      ))}
    </fieldset>
  );
}

function Enrol({ apps, run }: { readonly apps: readonly App[]; readonly run: Run }): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const orgId = useOrgId();
  const rpc = useRpc(ServerRuntimeService);
  const [request, setRequest] = useState("");
  const [name, setName] = useState("");
  const [workloadIdentity, setWorkloadIdentity] = useState("");
  const [chosen, setChosen] = useState<string[]>([]);
  const submit = async (event: FormEvent) => {
    event.preventDefault();
    const scopes = chosen.map((appId) => ({ orgId, appId }));
    const done = await run(() => rpc.enrolServerRuntime({ request: request.trim(), name, workloadIdentity, scopes }));
    if (done) {
      setRequest("");
      setName("");
      setWorkloadIdentity("");
      setChosen([]);
    }
  };
  return (
    <form className="ussd-form flex flex-col gap-3" aria-label={m.enrol} onSubmit={submit}>
      <h2 className="text-label font-medium">{m.enrol}</h2>
      <Field label={m.enrolRequest}>
        <Textarea required={true} value={request} onChange={(e) => setRequest(e.target.value)} />
      </Field>
      <Field label={m.runtimeName}>
        <Input required={true} value={name} onChange={(e) => setName(e.target.value)} />
      </Field>
      <Field label={m.workload}>
        <Input value={workloadIdentity} onChange={(e) => setWorkloadIdentity(e.target.value)} />
      </Field>
      <AppScopes id="ussd-enrol" apps={apps} chosen={chosen} onChange={setChosen} />
      <div>
        <Button type="submit" disabled={chosen.length === 0}>
          {m.enrol}
        </Button>
      </div>
    </form>
  );
}

function Details({
  runtime,
  apps,
  run,
  when,
}: {
  readonly runtime: ServerRuntime;
  readonly apps: readonly App[];
  readonly run: Run;
  readonly when: (t: Timestamp | undefined) => string;
}): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const orgId = useOrgId();
  const rpc = useRpc(ServerRuntimeService);
  const active = runtime.status === ServerRuntimeStatus.ACTIVE;
  // Apps of other organisations are not listed here and are kept as they are.
  const others: Scope[] = runtime.scopes.filter((s) => s.orgId !== orgId);
  const [chosen, setChosen] = useState(() => runtime.scopes.filter((s) => s.orgId === orgId).map((s) => s.appId));
  const [rotation, setRotation] = useState("");
  const [reason, setReason] = useState("");
  const serverRuntimeId = runtime.id;
  return (
    <section className="flex flex-col gap-4" aria-label={runtime.name}>
      <h2 className="text-label font-medium">{runtime.name}</h2>
      {!active && <p className="text-sm">{m.revokedReason(runtime.revokedReason)}</p>}
      <DataTable
        caption={m.keys}
        heads={[m.generation, m.thumbprint, m.backend, m.created, m.retired]}
        rows={runtime.keys.map((k) => ({
          key: String(k.generation),
          cells: [
            String(k.generation),
            <span key="t" className="font-mono break-all">
              {k.thumbprint}
            </span>,
            RuntimeKeyBackend[k.backend],
            when(k.createdAt),
            when(k.retiredAt),
          ],
        }))}
      />
      {active && (
        <>
          <AppScopes id="ussd-scopes" apps={apps} chosen={chosen} onChange={setChosen} />
          <div>
            <Button
              variant="secondary"
              disabled={chosen.length + others.length === 0}
              onClick={() =>
                void run(() =>
                  rpc.setServerRuntimeScopes({
                    serverRuntimeId,
                    scopes: [...others, ...chosen.map((appId) => ({ orgId, appId }))],
                  }),
                )
              }
            >
              {m.saveScopes}
            </Button>
          </div>
          <Field label={m.rotateRequest}>
            <Textarea value={rotation} onChange={(e) => setRotation(e.target.value)} />
          </Field>
          <div>
            <Button
              variant="secondary"
              disabled={rotation.trim() === ""}
              onClick={async () => {
                if (await run(() => rpc.rotateServerRuntime({ serverRuntimeId, request: rotation.trim() }))) {
                  setRotation("");
                }
              }}
            >
              {m.rotate}
            </Button>
          </div>
          <Field label={m.revokeReason}>
            <Input value={reason} onChange={(e) => setReason(e.target.value)} />
          </Field>
          <div>
            <AlertDialog
              title={m.revokeTitle(runtime.name)}
              description={m.revokeBody(runtime.name)}
              labels={{ cancel: m.cancel, confirm: m.revoke }}
              trigger={
                <Button variant="danger" disabled={reason.trim() === ""}>
                  {m.revoke}
                </Button>
              }
              onConfirm={() => void run(() => rpc.revokeServerRuntime({ serverRuntimeId, reason: reason.trim() }))}
            />
          </div>
        </>
      )}
    </section>
  );
}
