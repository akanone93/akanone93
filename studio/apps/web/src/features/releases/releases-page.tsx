// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { timestampDate } from "@bufbuild/protobuf/wkt";
import { useLingui } from "@lingui/react";
import type { Release, Rollout } from "@plux/api";
import { StatusPill } from "@plux/ui";
import { Link, useParams } from "@tanstack/react-router";
import type { ReactElement, ReactNode } from "react";
import { PageEmpty } from "../../components/page.tsx";
import { Table } from "../security/parts.tsx";
import { useEnvironment, useScope } from "../security/use-security.ts";
import { ChannelPicker } from "./channel-picker.tsx";
import { EnvironmentPicker } from "./environment-picker.tsx";
import { Frame } from "./frame.tsx";
import { releasesMessages, stateNames } from "./releases.messages.ts";
import { defaultChannel } from "./releases.schema.ts";
import { ReleasesTabs } from "./tabs.tsx";
import { useChannelKey, useChannels, useReleases, useRollouts } from "./use-releases.ts";

/** A3: the releases of one environment, newest first; the one the channel `?channel` serves is marked, with the rollout of each on it. */
export function ReleasesPage(): ReactElement {
  const m = releasesMessages(useLingui().i18n);
  const { app, env } = useScope();
  const channel = useChannelKey();
  const org = (useParams({ strict: false }) as { org?: string }).org ?? "";
  const environment = useEnvironment(app, env);
  const releases = useReleases(app, environment.environment?.id);
  const rollouts = useRollouts(app);
  const channels = useChannels(app, environment.environment?.id);
  const live = channels.data?.find((c) => c.key === channel)?.releaseSequence ?? 0n;
  const here = (rollouts.data?.rollouts ?? []).filter((r) => r.environmentKey === env && r.channel === channel);
  return (
    <Frame
      id="releases-title"
      nav={<ReleasesTabs />}
      actions={<EnvironmentPicker />}
      title={m.timelineTitle}
      caption={m.timelineCaption}
      loading={environment.loading || releases.isPending || rollouts.isPending}
      failed={environment.failed || releases.isError || rollouts.isError}
      error={releases.error ?? rollouts.error}
    >
      <div className="flex items-end gap-3">
        <ChannelPicker app={app} environmentId={environment.environment?.id} />
      </div>
      {(releases.data?.releases ?? []).length === 0 ? (
        <PageEmpty icon="rocket-launch" text={m.noReleases} />
      ) : (
        <Table
          caption={m.timelineTitle}
          heads={[m.colRelease, m.colLive, m.colCreated, m.colNotes, m.colRollout, m.colShare]}
          rows={(releases.data?.releases ?? []).map((r) => ({
            key: r.id,
            cells: [
              <Link
                key="r"
                to="/o/$org/apps/$app/releases/$releaseId"
                params={{ org, app, releaseId: String(r.sequence) } as never}
                search={{ env, ...(channel !== defaultChannel && { channel }) }}
              >
                {String(r.sequence)}
              </Link>,
              ...releaseCells(
                m,
                r,
                live,
                here.find((x) => x.candidateSequence === r.sequence),
              ),
            ],
          }))}
        />
      )}
    </Frame>
  );
}

/** What the timeline says about a release after its number: whether it is live, when, why, and its rollout. */
function releaseCells(
  m: ReturnType<typeof releasesMessages>,
  r: Release,
  live: bigint,
  rollout: Rollout | undefined,
): ReactNode[] {
  return [
    r.sequence === live ? <StatusPill key="l" status="success" label={m.live} /> : "",
    r.createdAt === undefined ? m.never : timestampDate(r.createdAt).toLocaleString(),
    r.rollbackOf > 0n ? m.rollbackOf(String(r.rollbackOf)) : r.notes,
    rollout === undefined ? (
      m.noRollout
    ) : (
      <StatusPill key="s" status={pillOf(rollout.state)} label={stateNames(m)[rollout.state] ?? ""} />
    ),
    rollout === undefined ? "" : `${rollout.basisPoints / 100}%`,
  ];
}

export function pillOf(state: number): "success" | "warning" | "danger" | "neutral" {
  if (state === 2 || state === 5) {
    return "success";
  }
  if (state === 3 || state === 4) {
    return "warning";
  }
  return state === 7 || state === 8 ? "danger" : "neutral";
}
