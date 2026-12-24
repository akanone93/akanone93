// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { UssdPushService, type UssdPushSettings } from "@plux/api";
import { limitDefault } from "@plux/schema";
import { Button, Field, Input } from "@plux/ui";
import { Checkbox } from "@plux/ui/components/checkbox";
import { type FormEvent, type ReactElement, useState } from "react";
import { PageEmpty } from "../../components/page.tsx";
import { useCan, useRpc } from "../admin/use-admin.ts";
import { Frame, PendingApproval, type Run, useChange, useUssdQuery } from "./parts.tsx";
import { type Target, TargetFields, useAppTarget } from "./route-fields.tsx";
import { ussdMessages } from "./ussd.messages.ts";

/**
 * What an app may push in one environment: each use its own switch, approved by someone else, with the limits, quiet
 * hours and consent rules that hold (STU-143, USSD-029). Step-up is asked for by the session.
 */
export function PushPage(): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const rpc = useRpc(UssdPushService);
  const { apps, target, setChosen } = useAppTarget();
  const { run, error } = useChange();
  const read = useUssdQuery(
    ["push", target.appId, target.environment],
    () => rpc.getUssdPushSettings({ ...target }),
    target.appId !== "",
  );
  const settings = read.data?.settings;
  return (
    <Frame
      id="ussd-push"
      title={m.pushTitle}
      caption={m.pushCaption}
      loading={apps.isPending || (target.appId !== "" && read.isPending)}
      error={apps.error ?? read.error}
      saveError={error}
    >
      {target.appId === "" ? (
        <PageEmpty text={m.noApps} />
      ) : (
        <>
          <div className="flex flex-wrap items-end gap-3">
            <TargetFields apps={apps.data?.apps ?? []} value={target} onChange={setChosen} />
          </div>
          {settings !== undefined && (
            <PushForm
              key={`${target.appId}:${target.environment}:${settings.version}`}
              target={target}
              settings={settings}
              run={run}
            />
          )}
          <section className="flex flex-col gap-1" aria-label={m.pushRulesTitle}>
            <h2 className="text-label font-medium">{m.pushRulesTitle}</h2>
            <ul className="list-disc ps-5 text-body">
              <li>{m.ruleConsent}</li>
              <li>{m.ruleLimit(String(limitDefault("ussd.pushPerNumberPerDay")))}</li>
              <li>{m.ruleQuiet}</li>
              <li>{m.rulePin}</li>
              <li>{m.ruleAudit}</li>
            </ul>
          </section>
        </>
      )}
    </Frame>
  );
}

function PushForm({
  target,
  settings,
  run,
}: {
  readonly target: Target;
  readonly settings: UssdPushSettings;
  readonly run: Run;
}): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const rpc = useRpc(UssdPushService);
  const canManage = useCan("ussd.push.manage");
  const [confirmation, setConfirmation] = useState(settings.confirmation);
  const [serverPrompt, setServerPrompt] = useState(settings.serverPrompt);
  const [pinInPush, setPinInPush] = useState(settings.pinInPush);
  const [name, setName] = useState(settings.registeredName);
  const [start, setStart] = useState(settings.quietHours?.start ?? "");
  const [end, setEnd] = useState(settings.quietHours?.end ?? "");
  const [timeZone, setTimeZone] = useState(settings.quietHours?.timeZone ?? "");
  const [pending, setPending] = useState<string>();
  const submit = async (event: FormEvent) => {
    event.preventDefault();
    await run(async () => {
      const answer = await rpc.setUssdPushSettings({
        expectedVersion: settings.version,
        settings: {
          ...target,
          confirmation,
          serverPrompt,
          pinInPush,
          registeredName: name.trim(),
          quietHours: { start, end, timeZone: timeZone.trim() },
        },
      });
      setPending(answer.pendingApproval === "" ? undefined : answer.pendingApproval);
    });
  };
  const uses = [
    ["ussd-push-confirmation", m.useConfirmation, confirmation, setConfirmation],
    ["ussd-push-prompt", m.useServerPrompt, serverPrompt, setServerPrompt],
    ["ussd-push-pin", m.usePinInPush, pinInPush, setPinInPush],
  ] as const;
  return (
    <form className="ussd-form flex flex-col gap-3" aria-label={m.pushTitle} onSubmit={submit}>
      {pending !== undefined && <PendingApproval request={pending} />}
      {uses.map(([id, label, on, set]) => (
        <div key={id} className="flex items-center gap-2 text-sm">
          <Checkbox id={id} checked={on} disabled={!canManage} onCheckedChange={(v) => set(v === true)} />
          <label htmlFor={id}>{label}</label>
        </div>
      ))}
      <p className="text-caption text-muted-foreground">{m.approvalNote}</p>
      <Field label={m.registeredName}>
        <Input required={true} value={name} onChange={(e) => setName(e.target.value)} />
      </Field>
      <div className="flex flex-wrap items-end gap-3">
        <Field label={m.quietStart}>
          <Input type="time" required={true} value={start} onChange={(e) => setStart(e.target.value)} />
        </Field>
        <Field label={m.quietEnd}>
          <Input type="time" required={true} value={end} onChange={(e) => setEnd(e.target.value)} />
        </Field>
        <Field label={m.timeZone}>
          <Input required={true} value={timeZone} onChange={(e) => setTimeZone(e.target.value)} />
        </Field>
      </div>
      <div>
        <Button type="submit" disabled={!canManage}>
          {m.save}
        </Button>
      </div>
    </form>
  );
}
