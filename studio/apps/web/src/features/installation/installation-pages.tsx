// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { timestampDate } from "@bufbuild/protobuf/wkt";
import { createClient } from "@connectrpc/connect";
import { useLingui } from "@lingui/react";
import { IdentityService, InstallationService, OrgService } from "@plux/api";
import { useQuery } from "@tanstack/react-query";
import type { ReactElement, ReactNode } from "react";
import { type DataRow, DataTable, PageFrame } from "../../components/page.tsx";
import { useApp } from "../../lib/use-app.tsx";
import { installationMessages } from "./installation.messages.ts";

function Frame({
  id,
  title,
  caption,
  loading = false,
  failed = false,
  error,
  children,
}: {
  readonly id: string;
  readonly title: string;
  readonly caption: string;
  readonly loading?: boolean;
  readonly failed?: boolean;
  readonly error?: unknown;
  readonly children: ReactNode;
}): ReactElement {
  const m = installationMessages(useLingui().i18n);
  return (
    <PageFrame id={id} title={title} caption={caption} loading={loading} failed={failed} error={error} labels={m}>
      {children}
    </PageFrame>
  );
}

function Table({
  caption,
  heads,
  rows,
  empty,
}: {
  readonly caption: string;
  readonly heads: readonly string[];
  readonly rows: readonly DataRow[];
  readonly empty: string;
}): ReactElement {
  return <DataTable caption={caption} heads={heads} rows={rows} empty={empty} />;
}

function useInstallationQuery<T>(key: string, read: (api: ReturnType<typeof clients>) => Promise<T>) {
  const { session } = useApp();
  return useQuery({ queryKey: ["installation", key], queryFn: () => read(clients(session.transport)) });
}

function clients(transport: Parameters<typeof createClient>[1]) {
  return {
    installation: createClient(InstallationService, transport),
    org: createClient(OrgService, transport),
    identity: createClient(IdentityService, transport),
  };
}

/** I1: whether each part of the installation answers (STU-116, §4.3 #22). */
export function HealthPage(): ReactElement {
  const m = installationMessages(useLingui().i18n);
  const q = useInstallationQuery("health", (c) => c.installation.getInstallationHealth({}));
  return (
    <Frame id="inst-health" title={m.healthTitle} caption={m.healthCaption} loading={q.isPending} failed={q.isError}>
      <Table
        caption={m.healthTitle}
        heads={[m.colCheck, m.colResult]}
        empty={m.nothing}
        rows={(q.data?.checks ?? []).map((c) => ({
          key: c.name,
          cells: [c.name, c.healthy ? m.healthy : m.unhealthy],
        }))}
      />
    </Frame>
  );
}

/** I2: every organisation of the installation, with its size (STU-116, §4.3 #22). */
export function OrganisationsPage(): ReactElement {
  const m = installationMessages(useLingui().i18n);
  const q = useInstallationQuery("organisations", (c) => c.installation.listInstallationOrganizations({}));
  return (
    <Frame
      id="inst-orgs"
      title={m.organisationsTitle}
      caption={m.organisationsCaption}
      loading={q.isPending}
      failed={q.isError}
      error={q.error}
    >
      <Table
        caption={m.organisationsTitle}
        heads={[m.colName, m.colCreated, m.colMembers, m.colApps]}
        empty={m.nothing}
        rows={(q.data?.organizations ?? []).map((o) => ({
          key: o.id,
          cells: [o.name, new Date(Number(o.createdAtMs)).toLocaleString(), String(o.memberCount), String(o.appCount)],
        }))}
      />
    </Frame>
  );
}

/** I3: the space each store the server measures uses; today that is the database alone. */
export function StoragePage(): ReactElement {
  const m = installationMessages(useLingui().i18n);
  const q = useInstallationQuery("storage", (c) => c.installation.getInstallationStorage({}));
  return (
    <Frame id="inst-storage" title={m.storageTitle} caption={m.storageCaption} loading={q.isPending} failed={q.isError}>
      <Table
        caption={m.storageTitle}
        heads={[m.colArea, m.colBytes]}
        empty={m.nothing}
        rows={(q.data?.areas ?? []).map((a) => ({
          key: a.area,
          cells: [a.area, `${(Number(a.bytes) / 1024 ** 2).toFixed(1)} MiB`],
        }))}
      />
    </Frame>
  );
}

/** I4: the jobs of each queue that wait, retry after a failure or were discarded. */
export function JobsPage(): ReactElement {
  const m = installationMessages(useLingui().i18n);
  const q = useInstallationQuery("jobs", (c) => c.installation.listInstallationJobs({}));
  // A state this build does not know is shown as the server names it.
  const states: Readonly<Record<string, string>> = {
    waiting: m.jobWaiting,
    retrying: m.jobRetrying,
    discarded: m.jobDiscarded,
  };
  return (
    <Frame id="inst-jobs" title={m.jobsTitle} caption={m.jobsCaption} loading={q.isPending} failed={q.isError}>
      <Table
        caption={m.jobsTitle}
        heads={[m.colQueue, m.colState, m.colCount]}
        empty={m.nothing}
        rows={(q.data?.jobs ?? []).map((j) => ({
          key: `${j.queue}/${j.state}`,
          cells: [j.queue, states[j.state] ?? j.state, String(j.count)],
        }))}
      />
    </Frame>
  );
}

/** I5: backups; the server records none yet, so the page says so instead of guessing (§4.3 #22). */
export function BackupsPage(): ReactElement {
  const m = installationMessages(useLingui().i18n);
  return (
    <Frame id="inst-backups" title={m.backupsTitle} caption={m.backupsCaption}>
      <p className="text-body text-muted-foreground">{m.backupsNote}</p>
    </Frame>
  );
}

/** I6: the CI issuers the installation trusts (ADR-0026). */
export function IssuersPage(): ReactElement {
  const m = installationMessages(useLingui().i18n);
  const q = useInstallationQuery("issuers", (c) => c.installation.listTrustedIssuers({}));
  return (
    <Frame id="inst-issuers" title={m.issuersTitle} caption={m.issuersCaption} loading={q.isPending} failed={q.isError}>
      <Table
        caption={m.issuersTitle}
        heads={[m.issuer, m.audience, m.subjectPattern]}
        empty={m.nothing}
        rows={(q.data?.issuers ?? []).map((i) => ({
          key: i.issuer,
          cells: [i.issuer, i.audience, i.subjectPattern],
        }))}
      />
    </Frame>
  );
}

/** I7: the installation's own audit chain, newest first. */
export function InstallationAuditPage(): ReactElement {
  const m = installationMessages(useLingui().i18n);
  const q = useInstallationQuery("audit", (c) =>
    c.identity.listAuditEntries({ page: { pageSize: 200, orderBy: "sequence desc" } }),
  );
  return (
    <Frame id="inst-audit" title={m.auditTitle} caption={m.auditCaption} loading={q.isPending} failed={q.isError}>
      <Table
        caption={m.auditTitle}
        heads={[m.colTime, m.colActor, m.colAction, m.colResource]}
        empty={m.nothing}
        rows={(q.data?.entries ?? []).map((e) => ({
          key: e.id,
          cells: [
            e.time === undefined ? "" : timestampDate(e.time).toLocaleString(),
            e.actor?.display || e.actor?.id || "",
            e.action,
            `${e.targetKind} ${e.targetId}`.trim(),
          ],
        }))}
      />
    </Frame>
  );
}
