// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { Timestamp } from "@bufbuild/protobuf/wkt";
import { useLingui } from "@lingui/react";
import { AppService } from "@plux/api";
import { AlertDialog, Button, Field, Icon, Select, StatusPill, Tooltip } from "@plux/ui";
import { useNavigate, useParams, useSearch } from "@tanstack/react-router";
import { type ReactElement, useState } from "react";
import { chooseCurrentApp, rememberedApp } from "../../lib/current-app.ts";
import { adminMessages } from "./admin.messages.ts";
import type { EnvironmentsSearch } from "./admin.schema.ts";
import { CreateForm, Frame, fmt, Table } from "./parts.tsx";
import { pageSize, useAdminQuery, useCan, useOrgId, useRpc, useRun } from "./use-admin.ts";

/**
 * O32: the environments of each app and their secrets (STU-116, SEC-106). A secret's value is written once and never
 * shown again, only the last characters the server keeps as a hint; setting or deleting one asks for the security key
 * first (SEC-103), which the session does when the server refuses without it.
 *
 * The page opens on the app the navigation is about, so a secret is never set in another app than the sidebar names;
 * `?app&env` keep a choice made here, and the navigation follows `?app`.
 */
export function EnvironmentsPage(): ReactElement {
  const m = adminMessages(useLingui().i18n);
  const organizationId = useOrgId();
  const apps = useRpc(AppService);
  const { run, failed, error } = useRun();
  const { org = "" } = useParams({ strict: false }) as { org?: string };
  const search = useSearch({ strict: false }) as EnvironmentsSearch;
  const navigate = useNavigate();
  const show = (choice: EnvironmentsSearch) =>
    void navigate({ to: "/o/$org/admin/environments", params: { org }, search: choice });
  const appList = useAdminQuery(["apps", organizationId], () => apps.listApps({ organizationId, page: { pageSize } }));
  const appId =
    chooseCurrentApp({
      inPath: undefined,
      inSearch: search.app,
      remembered: rememberedApp(organizationId),
      readable: (appList.data?.apps ?? []).map((a) => a.id),
    }) ?? "";
  const envList = useAdminQuery(
    ["environments", appId],
    () => apps.listEnvironments({ appId, page: { pageSize } }),
    appId !== "",
  );
  const environments = envList.data?.environments ?? [];
  const environment =
    environments.find((e) => e.key === search.env) ??
    environments.find((e) => e.key === "development") ??
    environments[0];
  const environmentId = environment?.id ?? "";
  const environmentName = environment === undefined ? "" : environment.name || environment.key;
  const secrets = useAdminQuery(
    ["secrets", environmentId],
    () => apps.listSecrets({ environmentId, page: { pageSize } }),
    environmentId !== "",
  );
  return (
    <Frame
      id="admin-environments"
      title={m.environmentsTitle}
      caption={m.environmentsCaption}
      loading={appList.isPending}
      failed={appList.isError || envList.isError || secrets.isError}
      error={appList.error ?? envList.error ?? secrets.error}
      saveFailed={failed}
      saveError={error}
    >
      <Field label={m.environmentsApp}>
        <Select
          label={m.environmentsApp}
          options={(appList.data?.apps ?? []).map((a) => ({ value: a.id, label: a.name }))}
          value={appId}
          onValueChange={(app) => show({ app })}
        />
      </Field>
      <Table
        caption={m.environmentsTitle}
        heads={[m.colKey, m.colName, m.environmentsProduction, ""]}
        empty={m.nothing}
        rows={environments.map((e) => ({
          key: e.id,
          cells: [
            <span key="k" className="font-mono">
              {e.key}
            </span>,
            e.name,
            e.production ? (
              <StatusPill key="p" status="warning" label={m.environmentsProduction} />
            ) : (
              <span key="p" className="text-muted-foreground">
                {m.no}
              </span>
            ),
            // The environment whose secrets are listed below says so; the others show theirs.
            <Button
              key="s"
              size="sm"
              variant={e.id === environmentId ? "secondary" : "ghost"}
              aria-pressed={e.id === environmentId}
              onClick={() => show({ app: appId, env: e.key })}
            >
              {e.id === environmentId ? m.environmentsShowing : m.environmentsShowSecrets}
            </Button>,
          ],
        }))}
      />
      <NewEnvironment appId={appId} run={run} />
      <Secrets
        environmentId={environmentId}
        environmentName={environmentName}
        secrets={secrets.data?.secrets ?? []}
        run={run}
      />
    </Frame>
  );
}

type Run = ReturnType<typeof useRun>["run"];

/** The button that opens the fields creating an environment of the chosen app, and those fields until it is made. */
function NewEnvironment({ appId, run }: { readonly appId: string; readonly run: Run }): ReactElement {
  const m = adminMessages(useLingui().i18n);
  const apps = useRpc(AppService);
  const canEnvironments = useCan("environment.manage");
  const [creating, setCreating] = useState(false);
  return !creating ? (
    <div>
      <Tooltip content={canEnvironments ? undefined : m.noPermission} disabledTrigger={!canEnvironments}>
        <Button variant="secondary" disabled={!canEnvironments || appId === ""} onClick={() => setCreating(true)}>
          <Icon name="plus" />
          {m.environmentsNew}
        </Button>
      </Tooltip>
    </div>
  ) : (
    <CreateForm
      fields={[
        { name: "key", label: m.colKey, required: true },
        { name: "name", label: m.colName, required: true },
        {
          name: "production",
          label: m.environmentsProduction,
          options: [
            { value: "no", label: m.no },
            { value: "yes", label: m.yes },
          ],
        },
      ]}
      submit={m.environmentsCreate}
      disabled={!canEnvironments || appId === ""}
      deniedReason={m.noPermission}
      onSubmit={async (v) => {
        const done = await run(() =>
          apps.createEnvironment({ appId, key: v("key"), name: v("name"), production: v("production") === "yes" }),
        );
        if (done) {
          setCreating(false);
        }
        return done;
      }}
    />
  );
}

/**
 * The secrets of one environment: their keys, the last characters of their values and when they changed; one is set
 * with its key and value, and one is deleted after a confirmation, as what names it stops getting a value (SEC-106).
 */
function Secrets(props: {
  readonly environmentId: string;
  readonly environmentName: string;
  readonly secrets: readonly {
    readonly key: string;
    readonly hint: string;
    readonly updatedAt?: Timestamp | undefined;
  }[];
  readonly run: Run;
}): ReactElement {
  const { environmentId, environmentName, secrets, run } = props;
  const m = adminMessages(useLingui().i18n);
  const apps = useRpc(AppService);
  const canSecrets = useCan("secrets.manage");
  const [deleting, setDeleting] = useState<string | null>(null);
  return (
    <>
      <h2 className="text-label font-medium">{m.secretsOf(environmentName)}</h2>
      <p className="text-body text-muted-foreground">{m.secretsNote}</p>
      <Table
        caption={m.secretsOf(environmentName)}
        heads={[m.colKey, m.secretsHint, m.secretsUpdated, ""]}
        empty={m.nothing}
        rows={secrets.map((s) => ({
          key: s.key,
          cells: [
            <span key="k" className="font-mono">
              {s.key}
            </span>,
            <span key="h" className="font-mono">
              {s.hint}
            </span>,
            fmt(s.updatedAt, m.never),
            <Tooltip key="d" content={canSecrets ? undefined : m.noPermission} disabledTrigger={!canSecrets}>
              <Button size="sm" variant="danger" disabled={!canSecrets} onClick={() => setDeleting(s.key)}>
                {m.delete}
              </Button>
            </Tooltip>,
          ],
        }))}
      />
      <CreateForm
        fields={[
          { name: "key", label: m.colKey, required: true },
          { name: "value", label: m.secretsValue, type: "password", required: true },
        ]}
        submit={m.secretsSet}
        disabled={!canSecrets || environmentId === ""}
        deniedReason={m.noPermission}
        onSubmit={(v) => run(() => apps.setSecret({ environmentId, key: v("key"), value: v("value") }))}
      />
      {/* Deleting a secret breaks what names it and cannot be undone: it is confirmed first. */}
      <AlertDialog
        open={deleting !== null}
        onOpenChange={(open) => {
          if (!open) {
            setDeleting(null);
          }
        }}
        title={m.secretDeleteTitle(deleting ?? "")}
        description={m.secretDeleteText(environmentName)}
        labels={{ cancel: m.cancel, confirm: m.delete }}
        onConfirm={() => {
          const key = deleting;
          setDeleting(null);
          if (key !== null) {
            void run(() => apps.deleteSecret({ environmentId, key }));
          }
        }}
      />
    </>
  );
}
