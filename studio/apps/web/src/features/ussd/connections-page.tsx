// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { type GatewayProfile, type UssdAdapter, UssdAdapterService } from "@plux/api";
import { AlertDialog, Button, Field, Input, Select, StatusPill } from "@plux/ui";
import { Alert, AlertDescription } from "@plux/ui/components/alert";
import { Checkbox } from "@plux/ui/components/checkbox";
import { type FormEvent, type ReactElement, useState } from "react";
import { DataTable } from "../../components/page.tsx";
import { pageSize, splitList, useCan, useOrgId, useRpc } from "../admin/use-admin.ts";
import { Frame, PendingApproval, type Run, useChange, useUssdQuery } from "./parts.tsx";
import { ussdMessages } from "./ussd.messages.ts";

/**
 * The organisation's connections to operators and providers, with their health. A secret is written and never read
 * back, and an endpoint outside the data-residency region is warned about without blocking (STU-141, STU-145,
 * USSD-010, USSD-037).
 */
export function ConnectionsPage(): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const orgId = useOrgId();
  const rpc = useRpc(UssdAdapterService);
  const canManage = useCan("ussd.adapters.manage");
  const { run, error } = useChange();
  const connections = useUssdQuery(["adapters", orgId], () => rpc.listUssdAdapters({ orgId, page: { pageSize } }));
  const profiles = useUssdQuery(["profiles", orgId], () => rpc.listGatewayProfiles({}));
  const [editing, setEditing] = useState<string>();
  const [pending, setPending] = useState<string>();
  const [callback, setCallback] = useState<string>();
  // A saved form starts afresh, so no secret stays in the page.
  const [round, setRound] = useState(0);
  const list = connections.data?.adapters ?? [];
  const offered = profiles.data?.profiles ?? [];
  const current = list.find((a) => a.id === editing);
  const health = (a: UssdAdapter) =>
    !a.enabled ? (
      <StatusPill status="neutral" label={m.disabled} />
    ) : a.ready ? (
      <StatusPill status="success" label={m.ready} />
    ) : (
      <StatusPill status="danger" label={m.notReady(a.problem)} />
    );
  return (
    <Frame
      id="ussd-connections"
      title={m.connectionsTitle}
      caption={m.connectionsCaption}
      loading={connections.isPending || profiles.isPending}
      error={connections.error ?? profiles.error}
      saveError={error}
    >
      {pending !== undefined && <PendingApproval request={pending} />}
      {callback !== undefined && (
        <Alert role="status">
          <AlertDescription>
            <span className="font-medium">{m.callbackTitle}: </span>
            <output className="font-mono break-all">{callback}</output>
            <p>{m.callbackNote}</p>
          </AlertDescription>
          <Button size="sm" variant="secondary" onClick={() => setCallback(undefined)}>
            {m.dismiss}
          </Button>
        </Alert>
      )}
      <DataTable
        caption={m.connectionsTitle}
        heads={[m.colName, m.colProfile, m.colHealth, m.colActions]}
        actions={true}
        empty={m.connectionsEmpty}
        rows={list.map((a) => ({
          key: a.id,
          cells: [
            <span key="n" className="flex flex-col gap-1">
              {a.name}
              {a.outsideResidencyRegion && (
                <span role="note" className="text-caption text-muted-foreground">
                  {m.residency}
                </span>
              )}
            </span>,
            offered.find((p) => p.id === a.profile)?.title ?? a.profile,
            health(a),
            <div key="a" className="flex justify-end gap-2">
              <Button size="sm" variant="secondary" disabled={!canManage} onClick={() => setEditing(a.id)}>
                {m.edit}
              </Button>
              <AlertDialog
                title={m.deleteTitle(a.name)}
                description={m.deleteBody}
                labels={{ cancel: m.cancel, confirm: m.delete }}
                trigger={
                  <Button size="sm" variant="ghost" disabled={!canManage}>
                    {m.delete}
                  </Button>
                }
                onConfirm={() => void run(() => rpc.deleteUssdAdapter({ id: a.id }))}
              />
            </div>,
          ],
        }))}
      />
      {canManage && (
        <ConnectionForm
          key={`${current?.id ?? "new"}:${current?.version ?? 0n}:${round}`}
          profiles={offered}
          connection={current}
          run={run}
          onCancel={() => setEditing(undefined)}
          onDone={(approval, path) => {
            setEditing(undefined);
            setRound((n) => n + 1);
            setPending(approval === "" ? undefined : approval);
            setCallback(path === "" ? undefined : path);
          }}
        />
      )}
    </Frame>
  );
}

/** Creates a connection, or changes `connection`: the fields are those of its profile. */
function ConnectionForm({
  profiles,
  connection,
  run,
  onCancel,
  onDone,
}: {
  readonly profiles: readonly GatewayProfile[];
  readonly connection: UssdAdapter | undefined;
  readonly run: Run;
  readonly onCancel: () => void;
  readonly onDone: (approval: string, callbackPath: string) => void;
}): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const orgId = useOrgId();
  const rpc = useRpc(UssdAdapterService);
  const [profileId, setProfileId] = useState(connection?.profile ?? "");
  const [name, setName] = useState(connection?.name ?? "");
  const [values, setValues] = useState<Record<string, string>>(connection?.values ?? {});
  const [secrets, setSecrets] = useState<Record<string, string>>({});
  const [networks, setNetworks] = useState(connection?.allowedNetworks.join(", ") ?? "");
  const [region, setRegion] = useState(connection?.region ?? "");
  const [enabled, setEnabled] = useState(connection?.enabled ?? true);
  const profile = profiles.find((p) => p.id === (profileId || profiles[0]?.id));
  const fields = profile?.fields ?? [];
  const fieldValue = (field: { name: string; default: string }) => values[field.name] ?? field.default;
  const title = connection === undefined ? m.newConnection : m.editConnection(connection.name);
  const submit = async (event: FormEvent) => {
    event.preventDefault();
    const settings = {
      name,
      values: Object.fromEntries(
        fields.filter((f) => f.type !== "secret" && fieldValue(f) !== "").map((f) => [f.name, fieldValue(f)]),
      ),
      // Only what was typed is sent: a secret left blank keeps the stored one.
      secrets: Object.fromEntries(Object.entries(secrets).filter(([, v]) => v !== "")),
      allowedNetworks: splitList(networks),
      region: region.trim().toUpperCase(),
    };
    let approval = "";
    let path = "";
    const done = await run(async () => {
      if (connection === undefined) {
        const answer = await rpc.createUssdAdapter({ ...settings, orgId, profile: profile?.id ?? "" });
        path = answer.callbackPath;
      } else {
        const answer = await rpc.updateUssdAdapter({
          ...settings,
          id: connection.id,
          enabled,
          expectedVersion: connection.version,
        });
        approval = answer.pendingApproval;
      }
    });
    if (done) {
      onDone(approval, path);
    }
  };
  return (
    <form className="ussd-form flex flex-col gap-3" aria-label={title} onSubmit={submit}>
      <h2 className="text-label font-medium">{title}</h2>
      {connection === undefined && (
        <Field label={m.profile}>
          <Select
            label={m.profile}
            options={profiles.map((p) => ({ value: p.id, label: p.title }))}
            value={profile?.id ?? ""}
            onValueChange={(v) => {
              setProfileId(v);
              setValues({});
              setSecrets({});
            }}
          />
        </Field>
      )}
      <Field label={m.connectionName}>
        <Input required={true} value={name} onChange={(e) => setName(e.target.value)} />
      </Field>
      {fields.map((f) =>
        f.type === "boolean" ? (
          <div key={f.name} className="flex items-center gap-2 text-sm">
            <Checkbox
              id={`ussd-field-${f.name}`}
              checked={fieldValue(f) === "true"}
              onCheckedChange={(v) => setValues({ ...values, [f.name]: v === true ? "true" : "false" })}
            />
            <label htmlFor={`ussd-field-${f.name}`}>{f.label}</label>
          </div>
        ) : f.type === "secret" ? (
          <Field
            key={f.name}
            label={f.label}
            description={connection?.secretsSet.includes(f.name) === true ? m.secretSet : f.description}
          >
            <Input
              type="password"
              autoComplete="new-password"
              required={f.required && connection === undefined}
              value={secrets[f.name] ?? ""}
              onChange={(e) => setSecrets({ ...secrets, [f.name]: e.target.value })}
            />
          </Field>
        ) : (
          <Field key={f.name} label={f.label} description={f.description}>
            <Input
              type={f.type === "integer" ? "number" : "text"}
              required={f.required}
              value={fieldValue(f)}
              onChange={(e) => setValues({ ...values, [f.name]: e.target.value })}
            />
          </Field>
        ),
      )}
      <Field label={m.networks}>
        <Input value={networks} onChange={(e) => setNetworks(e.target.value)} />
      </Field>
      <Field label={m.region}>
        <Input value={region} onChange={(e) => setRegion(e.target.value)} />
      </Field>
      {connection !== undefined && (
        <div className="flex items-center gap-2 text-sm">
          <Checkbox id="ussd-enabled" checked={enabled} onCheckedChange={(v) => setEnabled(v === true)} />
          <label htmlFor="ussd-enabled">{m.enabled}</label>
        </div>
      )}
      <div className="flex gap-2">
        <Button type="submit" disabled={profile === undefined}>
          {connection === undefined ? m.create : m.save}
        </Button>
        {connection !== undefined && (
          <Button type="button" variant="ghost" onClick={onCancel}>
            {m.cancel}
          </Button>
        )}
      </div>
    </form>
  );
}
