// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { type App, AppService } from "@plux/api";
import { Button, Field, Input, Select } from "@plux/ui";
import { type ReactElement, useState } from "react";
import { pageSize, useOrgId, useRpc } from "../admin/use-admin.ts";
import { useUssdQuery } from "./parts.tsx";
import { ussdMessages } from "./ussd.messages.ts";

export interface Target {
  readonly appId: string;
  readonly environment: string;
}

/** The organisation's apps and the one chosen, the first of them until another is picked. */
export function useAppTarget() {
  const orgId = useOrgId();
  const rpc = useRpc(AppService);
  const apps = useUssdQuery(["apps", orgId], () => rpc.listApps({ organizationId: orgId, page: { pageSize } }));
  const [chosen, setChosen] = useState<Target>({ appId: "", environment: "production" });
  const target: Target = { ...chosen, appId: chosen.appId || (apps.data?.apps[0]?.id ?? "") };
  return { apps, target, setChosen };
}

/** An app and one of its environments, by the environment's key. */
export function TargetFields({
  apps,
  value,
  onChange,
}: {
  readonly apps: readonly App[];
  readonly value: Target;
  readonly onChange: (next: Target) => void;
}): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const rpc = useRpc(AppService);
  const environments = useUssdQuery(
    ["environments", value.appId],
    () => rpc.listEnvironments({ appId: value.appId, page: { pageSize } }),
    value.appId !== "",
  );
  return (
    <>
      <Field label={m.app}>
        <Select
          label={m.app}
          options={apps.map((a) => ({ value: a.id, label: a.name }))}
          value={value.appId}
          onValueChange={(appId) => onChange({ appId, environment: "production" })}
        />
      </Field>
      <Field label={m.environment}>
        <Select
          label={m.environment}
          options={(environments.data?.environments ?? []).map((e) => ({ value: e.key, label: e.name || e.key }))}
          value={value.environment}
          onValueChange={(environment) => onChange({ appId: value.appId, environment })}
        />
      </Field>
    </>
  );
}

/** One text per language; a language is added by its code. */
export function Translations({
  label,
  value,
  onChange,
}: {
  readonly label: (language: string) => string;
  readonly value: Readonly<Record<string, string>>;
  readonly onChange: (next: Record<string, string>) => void;
}): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const [code, setCode] = useState("");
  const languages = Object.keys(value).length === 0 ? ["en"] : Object.keys(value).sort();
  return (
    <div className="flex flex-wrap items-end gap-3">
      {languages.map((l) => (
        <Field key={l} label={label(l)}>
          <Input value={value[l] ?? ""} onChange={(e) => onChange({ ...value, [l]: e.target.value })} />
        </Field>
      ))}
      <Field label={m.languageCode}>
        <Input value={code} onChange={(e) => setCode(e.target.value.trim())} />
      </Field>
      <Button
        type="button"
        variant="ghost"
        disabled={code === "" || languages.includes(code)}
        onClick={() => {
          onChange({ ...Object.fromEntries(languages.map((l) => [l, value[l] ?? ""])), [code]: "" });
          setCode("");
        }}
      >
        {m.addLanguage}
      </Button>
    </div>
  );
}
