// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { AiService, type AiUsageRow } from "@plux/api";
import { Meter } from "@plux/ui";
import { ToggleGroup, ToggleGroupItem } from "@plux/ui/components/toggle-group";
import { type ReactElement, useState } from "react";
import { DataTable, PageStatus } from "../../components/page.tsx";
import { useMessages } from "../../lib/steady.ts";
import { type AiAdminMessages, aiAdminMessages } from "./ai-admin.messages.ts";
import { type Counts, countsOf, periodDays, type UsageGroup, type UsagePeriod, usageBy } from "./ai-setup.ts";
import { taskName } from "./ai-tasks.tsx";
import { useAdminQuery, useOrgId, useRpc } from "./use-admin.ts";

const monthlyTokens = "ai.tokensPerMonthPerOrganization";

function lineName(row: AiUsageRow, group: UsageGroup, m: AiAdminMessages): string {
  switch (group) {
    case "person":
      return row.actor?.display || m.unknownPerson;
    case "model":
      return m.optionOf(row.model, row.provider);
    case "task":
      return taskName(row.task, m);
  }
}

/** A choice of two to four words in a row. */
function Choice<T extends string>(p: {
  readonly label: string;
  readonly words: Readonly<Record<T, string>>;
  readonly value: T;
  readonly onChange: (value: T) => void;
}): ReactElement {
  return (
    <ToggleGroup
      aria-label={p.label}
      variant="outline"
      size="sm"
      spacing={0}
      value={[p.value]}
      onValueChange={(v) => {
        const next = (Object.keys(p.words) as T[]).find((k) => k === v[0]);
        if (next !== undefined) {
          p.onChange(next);
        }
      }}
    >
      {(Object.keys(p.words) as T[]).map((k) => (
        <ToggleGroupItem key={k} value={k}>
          {p.words[k]}
        </ToggleGroupItem>
      ))}
    </ToggleGroup>
  );
}

/** What the organisation's people used, per person, model or task and in total, beside its monthly limit (AI-041). */
export function Usage(): ReactElement {
  const { i18n } = useLingui();
  const m = useMessages(aiAdminMessages);
  const rpc = useRpc(AiService);
  const org = useOrgId();
  const [period, setPeriod] = useState<UsagePeriod>("month");
  const [group, setGroup] = useState<UsageGroup>("person");
  const days = periodDays(period, new Date());
  const usage = useAdminQuery(["ai-usage", org, days.from, days.to], () => rpc.getAiUsage(days));
  const total = countsOf(usage.data?.total);
  const { lines, rest } = usageBy(usage.data?.rows ?? [], total, group);
  const limit = usage.data?.limits.find((l) => l.key === monthlyTokens);
  const say = (n: bigint) => new Intl.NumberFormat(i18n.locale).format(n);
  const cells = (name: string, c: Counts) => [name, say(c.requests), say(c.calls), say(c.input), say(c.output)];
  return (
    <section aria-label={m.usage} className="flex flex-col gap-5">
      <h2>{m.usage}</h2>
      {limit !== undefined && (
        <div className="flex max-w-xl flex-col gap-2 text-sm">
          <div className="flex flex-wrap justify-between gap-2">
            <span>{m.monthLimit}</span>
            <span className="text-muted-foreground tabular-nums">
              {m.usedOf(say(limit.value), say(limit.effective))}
            </span>
          </div>
          <Meter
            layout="bar"
            label={m.monthLimit}
            value={Number(limit.value)}
            max={Number(limit.effective)}
            valueText={m.usedOf(say(limit.value), say(limit.effective))}
          />
        </div>
      )}
      <div className="flex flex-wrap gap-3">
        <Choice label={m.period} words={m.periods} value={period} onChange={setPeriod} />
        <Choice label={m.group} words={m.groups} value={group} onChange={setGroup} />
      </div>
      <PageStatus
        loading={usage.isPending}
        failed={usage.isError}
        error={usage.error}
        labels={{ loading: m.loading, loadFailed: m.usageFailed }}
      />
      {usage.isSuccess && (
        <DataTable
          caption={m.usage}
          heads={[m.groups[group], m.requests, m.calls, m.tokensIn, m.tokensOut]}
          empty={m.usageEmpty}
          rows={
            lines.length === 0
              ? []
              : [
                  ...lines.map((l) => ({ key: l.key, cells: cells(lineName(l.row, group, m), l) })),
                  ...(rest === undefined ? [] : [{ key: "rest", cells: cells(m.further, rest) }]),
                  {
                    key: "total",
                    cells: cells(m.total, total).map((c, i) => (
                      // biome-ignore lint/suspicious/noArrayIndexKey: cells have a fixed order
                      <strong key={i}>{c}</strong>
                    )),
                  },
                ]
          }
        />
      )}
    </section>
  );
}
