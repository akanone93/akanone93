// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { AppService, UssdService, type UssdSettings } from "@plux/api";
import { Button } from "@plux/ui";
import { Checkbox } from "@plux/ui/components/checkbox";
import { type ReactElement, useState } from "react";
import { PageEmpty } from "../../components/page.tsx";
import { withReason } from "../../components/refusal.tsx";
import { pageSize, useCan, useOrgId, useRpc } from "../admin/use-admin.ts";
import { Frame, useChange, useUssdQuery } from "./parts.tsx";
import { type Target, TargetFields, Translations } from "./route-fields.tsx";
import { filled } from "./route-model.ts";
import { ussdMessages } from "./ussd.messages.ts";

/** An app's settings on the text channel, per environment: whether it is paused and what people are then told. */
export function ChannelSettingsPage(): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const orgId = useOrgId();
  const appService = useRpc(AppService);
  const ussd = useRpc(UssdService);
  const apps = useUssdQuery(["apps", orgId], () => appService.listApps({ organizationId: orgId, page: { pageSize } }));
  const [chosen, setChosen] = useState<Target>({ appId: "", environment: "production" });
  const target = { ...chosen, appId: chosen.appId || (apps.data?.apps[0]?.id ?? "") };
  const settings = useUssdQuery(
    ["settings", target.appId, target.environment],
    () => ussd.getUssdSettings({ appId: target.appId, environment: target.environment }),
    target.appId !== "",
  );
  return (
    <Frame
      id="ussd-settings"
      title={m.settingsTitle}
      caption={m.settingsCaption}
      loading={apps.isPending}
      error={apps.error ?? settings.error}
    >
      {target.appId === "" ? (
        <PageEmpty text={m.noApps} />
      ) : (
        <>
          <div className="flex flex-wrap items-end gap-3">
            <TargetFields apps={apps.data?.apps ?? []} value={target} onChange={setChosen} />
          </div>
          {settings.data?.settings !== undefined && (
            <SettingsForm
              key={`${target.appId}:${target.environment}:${settings.data.settings.version}`}
              target={target}
              settings={settings.data.settings}
            />
          )}
        </>
      )}
    </Frame>
  );
}

function SettingsForm({
  target,
  settings,
}: {
  readonly target: Target;
  readonly settings: UssdSettings;
}): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const ussd = useRpc(UssdService);
  const canManage = useCan("ussd.manage");
  const { run, error } = useChange();
  const [paused, setPaused] = useState(settings.paused);
  const [message, setMessage] = useState<Record<string, string>>(settings.pausedMessage);
  const save = () =>
    run(() =>
      ussd.setUssdSettings({
        expectedVersion: settings.version,
        settings: { ...target, paused, pausedMessage: filled(message) },
      }),
    );
  return (
    <div className="flex flex-col gap-3">
      <div className="flex items-center gap-2 text-sm">
        <Checkbox id="ussd-paused" checked={paused} onCheckedChange={(v) => setPaused(v === true)} />
        <label htmlFor="ussd-paused">{m.paused}</label>
      </div>
      <Translations label={m.pausedMessage} value={message} onChange={setMessage} />
      {error !== null && (
        <p role="alert" className="text-sm text-destructive">
          {withReason(m.saveFailed, error)}
        </p>
      )}
      <div>
        <Button disabled={!canManage} onClick={() => void save()}>
          {m.save}
        </Button>
      </div>
    </div>
  );
}
