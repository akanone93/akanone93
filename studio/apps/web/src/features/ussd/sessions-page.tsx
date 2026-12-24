// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { timestampDate, timestampFromDate } from "@bufbuild/protobuf/wkt";
import { createClient } from "@connectrpc/connect";
import { useLingui } from "@lingui/react";
import { AnalyticsService, type DevEvent, UssdService } from "@plux/api";
import { Button, Field, Input, Select } from "@plux/ui";
import { Alert, AlertDescription, AlertTitle } from "@plux/ui/components/alert";
import { type FormEvent, type ReactElement, useEffect, useState } from "react";
import { DataTable, PageEmpty } from "../../components/page.tsx";
import { Refusal, reasonOf } from "../../components/refusal.tsx";
import { useApp } from "../../lib/use-app.tsx";
import { useCan, useOrgId, useRpc } from "../admin/use-admin.ts";
import { Frame, type Run, useChange, useUssdQuery } from "./parts.tsx";
import { type Target, TargetFields, useAppTarget } from "./route-fields.tsx";
import { ussdMessages } from "./ussd.messages.ts";

const days = 30;
const dayMs = 86_400_000;
/** How often new events of test sessions are asked for, and how many stay on the page. */
const pollMs = 2000;
const kept = 200;

/** The first moment of the period, taken once so that a query's key and request stay the same. */
function usePeriod() {
  const [period] = useState(() => {
    const to = new Date();
    return { from: new Date(to.getTime() - (days - 1) * dayMs), to };
  });
  return period;
}

/**
 * The text sessions of an app: what was metered per day and channel, where people drop off, and the live events of
 * sessions from test numbers (STU-150, CHN-030, USSD-038).
 */
export function SessionsPage(): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const { apps, target, setChosen } = useAppTarget();
  const canDebug = useCan("ussd.debug");
  const { run, error } = useChange();
  return (
    <Frame
      id="ussd-sessions"
      title={m.sessionsTitle}
      caption={m.sessionsCaption}
      loading={apps.isPending}
      error={apps.error}
      saveError={error}
    >
      {target.appId === "" ? (
        <PageEmpty text={m.noApps} />
      ) : (
        <>
          <div className="flex flex-wrap items-end gap-3">
            <TargetFields apps={apps.data?.apps ?? []} value={target} onChange={setChosen} />
          </div>
          <Usage target={target} />
          <DropOff key={target.appId} appId={target.appId} />
          {canDebug ? (
            <div key={`${target.appId}:${target.environment}`} className="flex flex-col gap-3">
              <TestNumbers target={target} run={run} />
              <Events target={target} />
            </div>
          ) : (
            <p className="text-caption text-muted-foreground">{m.debugNeeded}</p>
          )}
        </>
      )}
    </Frame>
  );
}

function Usage({ target }: { readonly target: Target }): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const orgId = useOrgId();
  const rpc = useRpc(UssdService);
  const { from, to } = usePeriod();
  const day = (d: Date) => d.toISOString().slice(0, 10);
  const usage = useUssdQuery(["usage", orgId, target.appId, day(from), day(to)], () =>
    rpc.getUssdUsage({ orgId, appId: target.appId, from: day(from), to: day(to) }),
  );
  const rows = (usage.data?.usage ?? []).filter((u) => u.environment === target.environment);
  return (
    <section className="flex flex-col gap-2" aria-label={m.usageTitle}>
      <h2 className="text-label font-medium">{m.usageTitle}</h2>
      {usage.error !== null ? (
        <Refusal error={usage.error} />
      ) : (
        <DataTable
          caption={m.usageTitle}
          heads={[m.colDay, m.colChannel, m.colSessions, m.colScreens, m.colPushes, m.colSms]}
          empty={m.usageEmpty}
          rows={rows.map((u) => ({
            key: `${u.day}:${u.channel}`,
            cells: [u.day, u.channel, ...[u.sessions, u.screens, u.pushes, u.smsSegments].map(String)],
          }))}
        />
      )}
    </section>
  );
}

function DropOff({ appId }: { readonly appId: string }): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const rpc = useRpc(AnalyticsService);
  const { from, to } = usePeriod();
  const [chosen, setChosen] = useState("");
  const [channel, setChannel] = useState("ussd");
  const funnels = useUssdQuery(["funnels", appId], () => rpc.listFunnels({ appId }));
  const list = funnels.data?.funnels ?? [];
  const id = chosen || (list[0]?.id ?? "");
  const result = useUssdQuery(
    ["funnel", id, channel],
    () =>
      rpc.getFunnelResult({
        id,
        from: timestampFromDate(from),
        to: timestampFromDate(to),
        channel: channel === "all" ? "" : channel,
      }),
    id !== "",
  );
  const failed = funnels.error ?? result.error;
  return (
    <section className="flex flex-col gap-2" aria-label={m.dropOffTitle}>
      <h2 className="text-label font-medium">{m.dropOffTitle}</h2>
      {failed !== null ? (
        <Refusal error={failed} />
      ) : list.length === 0 ? (
        !funnels.isPending && <p className="text-caption text-muted-foreground">{m.dropOffNone}</p>
      ) : (
        <>
          <div className="flex flex-wrap items-end gap-3">
            <Field label={m.funnel}>
              <Select
                label={m.funnel}
                options={list.map((f) => ({ value: f.id, label: f.name }))}
                value={id}
                onValueChange={setChosen}
              />
            </Field>
            <Field label={m.channelFilter}>
              <Select
                label={m.channelFilter}
                options={[
                  { value: "ussd", label: m.channelUssd },
                  { value: "all", label: m.channelAll },
                ]}
                value={channel}
                onValueChange={setChannel}
              />
            </Field>
          </div>
          <DataTable
            caption={m.dropOffTitle}
            heads={[m.colStep, m.colReached, m.colConversion]}
            empty={m.usageEmpty}
            rows={(result.data?.steps ?? []).map((s, i) => ({
              key: `${i}:${s.event}`,
              cells: [s.event, String(s.sessions), `${Math.round(s.conversion * 100)}%`],
            }))}
          />
        </>
      )}
    </section>
  );
}

function TestNumbers({ target, run }: { readonly target: Target; readonly run: Run }): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const rpc = useRpc(UssdService);
  const [number, setNumber] = useState("");
  const [label, setLabel] = useState("");
  const [hours, setHours] = useState("24");
  const numbers = useUssdQuery(["testNumbers", target.appId, target.environment], () =>
    rpc.listUssdTestNumbers({ ...target }),
  );
  const submit = async (event: FormEvent) => {
    event.preventDefault();
    const ttlSeconds = BigInt(Math.round(Number(hours) * 3600));
    if (await run(() => rpc.allowUssdTestNumber({ ...target, number, label, ttlSeconds }))) {
      setNumber("");
      setLabel("");
    }
  };
  return (
    <section className="flex flex-col gap-2" aria-label={m.testNumbersTitle}>
      <h2 className="text-label font-medium">{m.testNumbersTitle}</h2>
      <p className="text-caption text-muted-foreground">{m.testNumbersNote}</p>
      {numbers.error !== null ? (
        <Refusal error={numbers.error} />
      ) : (
        <DataTable
          caption={m.testNumbersTitle}
          heads={[m.colLabel, m.colExpires, m.colActions]}
          actions={true}
          empty={m.testNumbersEmpty}
          rows={(numbers.data?.testNumbers ?? []).map((n) => ({
            key: n.id,
            cells: [
              n.label,
              n.expiresAt === undefined ? "" : timestampDate(n.expiresAt).toLocaleString(),
              <div key="a" className="flex justify-end">
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => void run(() => rpc.removeUssdTestNumber({ ...target, id: n.id }))}
                >
                  {m.remove}
                </Button>
              </div>,
            ],
          }))}
        />
      )}
      <form className="flex flex-wrap items-end gap-3" aria-label={m.addNumber} onSubmit={submit}>
        <Field label={m.newNumber}>
          <Input
            type="tel"
            autoComplete="off"
            required={true}
            value={number}
            onChange={(e) => setNumber(e.target.value)}
          />
        </Field>
        <Field label={m.numberLabel}>
          <Input required={true} value={label} onChange={(e) => setLabel(e.target.value)} />
        </Field>
        <Field label={m.hours}>
          <Input type="number" min={1} required={true} value={hours} onChange={(e) => setHours(e.target.value)} />
        </Field>
        <Button type="submit" disabled={number === "" || label === "" || !(Number(hours) > 0)}>
          {m.addNumber}
        </Button>
      </form>
    </section>
  );
}

/** What one event says, in the server's redacted words. */
function detail(e: DevEvent): string {
  const p = e.payload;
  return p.case === "log" ? p.value.message : p.case === "error" ? p.value.nodePath : e.traceId;
}

/** Polls for new events while the page is open; they live in this component only. */
function Events({ target }: { readonly target: Target }): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  // The transport, not a client, is what the polling depends on: useRpc makes a new client at every render.
  const { transport } = useApp().session;
  const [events, setEvents] = useState<readonly DevEvent[]>([]);
  const [failed, setFailed] = useState<unknown>(null);
  const [attempt, setAttempt] = useState(0);
  const { appId, environment } = target;
  // biome-ignore lint/correctness/useExhaustiveDependencies: `attempt` restarts the polling after a failure.
  useEffect(() => {
    const rpc = createClient(UssdService, transport);
    let after = 0n;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const poll = async () => {
      try {
        const answer = await rpc.readUssdDebugEvents({ appId, environment, after });
        if (stopped) {
          return;
        }
        setFailed(null);
        const fresh = answer.events;
        if (fresh.length > 0) {
          after = fresh.reduce((max, e) => (e.sequence > max ? e.sequence : max), after);
          setEvents((old) => [...old, ...fresh].slice(-kept));
        }
        timer = setTimeout(() => void poll(), pollMs);
      } catch (e) {
        setFailed(e);
      }
    };
    void poll();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [transport, appId, environment, attempt]);
  return (
    <section className="flex flex-col gap-2" aria-label={m.eventsTitle}>
      <h2 className="text-label font-medium">{m.eventsTitle}</h2>
      {failed !== null && (
        // Not the shared refusal: its retry runs queries again, and the polling is none.
        <Alert variant="destructive" role="alert">
          <AlertTitle>{m.eventsStopped}</AlertTitle>
          {reasonOf(failed) !== "" && <AlertDescription>{reasonOf(failed)}</AlertDescription>}
          <Button variant="secondary" onClick={() => setAttempt((n) => n + 1)}>
            {m.reload}
          </Button>
        </Alert>
      )}
      <DataTable
        caption={m.eventsTitle}
        heads={[m.colTime, m.colKind, m.colDetail]}
        empty={m.eventsEmpty}
        rows={events.map((e) => ({
          key: String(e.sequence),
          cells: [new Date(Number(e.timeUnixMicros / 1000n)).toLocaleTimeString(), e.payload.case ?? "", detail(e)],
        }))}
      />
    </section>
  );
}
