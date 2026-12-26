// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { type KillSwitchEntry, KillSwitchScope } from "@plux/api";
import { Button, Field, Input } from "@plux/ui";
import { type ReactElement, useId, useState } from "react";
import { withReason } from "../../components/refusal.tsx";
import { useSummaries } from "../publish/use-publish.ts";
import { useEnvironment, usePermissions, useScope } from "../security/use-security.ts";
import { ChannelPicker } from "./channel-picker.tsx";
import { EnvironmentPicker } from "./environment-picker.tsx";
import { Frame } from "./frame.tsx";
import { useGuarded } from "./guarded.tsx";
import { releasesMessages } from "./releases.messages.ts";
import { ReleasesTabs } from "./tabs.tsx";
import { useChannelKey, useControl, useReleaseActions } from "./use-releases.ts";

type Messages = ReturnType<typeof releasesMessages>;

/** What a switch disables, in words, before its target. */
function scopeName(m: Messages, scope: KillSwitchScope): string {
  const names: Partial<Record<KillSwitchScope, string>> = {
    [KillSwitchScope.PLUGIN]: m.scopePlugin,
    [KillSwitchScope.PAGE]: m.scopePage,
    [KillSwitchScope.ACTION_GRAPH]: m.scopeAction,
    [KillSwitchScope.DATA_SOURCE]: m.scopeData,
    [KillSwitchScope.FUNCTION]: m.scopeFunction,
  };
  return names[scope] ?? "";
}

/**
 * A5 and D46: what is switched off on one channel of an environment, whatever it is, and switching a plugin off; both
 * off and on go through the step-up D3 (REL-060, SEC-103).
 */
export function KillSwitchPage(): ReactElement {
  const m = releasesMessages(useLingui().i18n);
  const { app, env } = useScope();
  const channel = useChannelKey();
  const environment = useEnvironment(app, env);
  const environmentId = environment.environment?.id;
  const control = useControl(app, environmentId, channel);
  const plugins = useSummaries(app);
  const actions = useReleaseActions(app);
  const { guard, dialog, failed, error } = useGuarded();
  const allowed = usePermissions().has("killswitch.manage");
  const [target, setTarget] = useState("");
  const suggestions = useId();
  const off = control.data?.switches ?? [];
  const id = environmentId ?? "";
  const keys = (plugins.data ?? []).map((s) => s.plugin?.key ?? "");
  const typed = target.trim();
  // A key no plugin has is taken by the server and ignored by devices: the plugin meant would stay on. It stays
  // possible, since a release may still serve a plugin that was deleted from the app.
  const unknown = typed !== "" && plugins.isSuccess && !keys.includes(typed);
  const switchOn = (k: KillSwitchEntry) => guard(() => actions.clearKillSwitch(id, channel, k.scope, k.target));
  return (
    <Frame
      nav={<ReleasesTabs />}
      actions={<EnvironmentPicker />}
      id="kill-title"
      title={m.killTitle}
      caption={m.killCaption}
      loading={environment.loading || control.isPending}
      failed={environment.failed || control.isError}
      error={control.error}
    >
      <div className="flex items-end gap-3">
        <ChannelPicker app={app} environmentId={environmentId} />
      </div>
      {control.data?.appKillSwitch === true && (
        <p role="status" className="text-body text-danger">
          {m.killAppWide}
        </p>
      )}
      <h2 className="text-heading">{m.killActive}</h2>
      {off.length === 0 ? (
        <p className="text-body text-muted-foreground">{m.killNone}</p>
      ) : (
        <ul className="flex flex-col gap-2">
          {off.map((k) => (
            <li key={`${k.scope}:${k.target}`} className="flex items-center gap-3">
              <span className="text-muted-foreground">{scopeName(m, k.scope)}</span>
              <span className="font-mono">{k.target}</span>
              <Button
                variant="secondary"
                disabled={!allowed}
                aria-label={`${m.killClear} ${k.target}`}
                onClick={() => switchOn(k)}
              >
                {m.killClear}
              </Button>
            </li>
          ))}
        </ul>
      )}
      <div className="flex items-end gap-2">
        <Field label={m.pluginLabel}>
          <Input value={target} list={suggestions} onChange={(e) => setTarget(e.target.value)} />
        </Field>
        <datalist id={suggestions}>
          {keys.map((key) => (
            <option key={key} value={key} />
          ))}
        </datalist>
        <Button
          variant="danger"
          disabled={!allowed || typed === ""}
          onClick={() => guard(() => actions.setKillSwitch(id, channel, typed).then(() => setTarget("")))}
        >
          {m.killSet}
        </Button>
      </div>
      {unknown && (
        <p role="status" className="text-body text-danger">
          {m.killUnknown(typed)}
        </p>
      )}
      {failed && (
        <p role="alert" className="text-body text-danger">
          {withReason(m.actionFailed, error)}
        </p>
      )}
      {dialog}
    </Frame>
  );
}
