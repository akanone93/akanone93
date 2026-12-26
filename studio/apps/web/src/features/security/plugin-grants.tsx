// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { Button, Field, Input, Select, Textarea } from "@plux/ui";
import { useNavigate } from "@tanstack/react-router";
import { type ReactElement, useEffect, useRef, useState } from "react";
import { dataMessages } from "../data/data.messages.ts";
import { CommitBar } from "../data/parts.tsx";
import { DataScope, useDataContext, usePluginChoices } from "../data/scope.tsx";
import { useCommit, usePluginJson } from "../data/use-draft.ts";
import { objects } from "../designers/db-schema-overlay.tsx";
import { designerMessages } from "../designers/designers.messages.ts";
import { isObject, type Json } from "../designers/use-document.ts";
import { uuidv7 } from "../plugin-canvas/screens.ts";
import { useFunctionList } from "../problems/use-validation.ts";
import { DeviceApiChoices } from "../shell-settings/index.ts";
import { Frame, SecurityTabs } from "./parts.tsx";
import { type SecurityMessages, securityMessages } from "./security.messages.ts";

/** What a plugin asks for, as the form edits it: the domains as text, one per line. */
export interface GrantsDraft {
  readonly functions: readonly Json[];
  readonly deviceApis: readonly string[];
  readonly domains: string;
}

const strings = (v: unknown): string[] => (Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : []);

const capabilitiesOf = (plugin: Json): Json => (isObject(plugin["capabilities"]) ? plugin["capabilities"] : {});

export function grantsOf(plugin: Json): GrantsDraft {
  const c = capabilitiesOf(plugin);
  return {
    functions: structuredClone(objects(c["functions"])),
    deviceApis: strings(c["deviceApis"]),
    domains: strings(c["networkDomains"]).join("\n"),
  };
}

/** The plugin document with the draft's grants. A list that is empty and was absent stays absent: nothing listed is nothing granted (FN-012). */
export function withGrants(plugin: Json, d: GrantsDraft): Json {
  const stored = capabilitiesOf(plugin);
  const next: Json = { ...stored };
  const lists: Json = {
    functions: d.functions,
    deviceApis: d.deviceApis,
    networkDomains: d.domains
      .split("\n")
      .map((s) => s.trim())
      .filter((s) => s !== ""),
  };
  for (const [key, items] of Object.entries(lists)) {
    if ((items as unknown[]).length > 0 || stored[key] !== undefined) {
      next[key] = items;
    }
  }
  if (Object.keys(next).length === 0) {
    return plugin;
  }
  return { ...plugin, capabilities: next };
}

/** The names in the validator's list of the development environment's functions. */
export function functionNames(list: ReturnType<typeof useFunctionList>): string[] {
  if (list === null || list === "pending") {
    return [];
  }
  return objects(JSON.parse(list.data))
    .map((f) => String(f["name"] ?? ""))
    .filter((n) => n !== "")
    .sort();
}

/** The functions a plugin may call, each with its alias, and the deployed ones it can add. */
function FunctionGrants(props: {
  readonly value: readonly Json[];
  readonly disabled: boolean;
  readonly m: SecurityMessages;
  readonly onChange: (value: readonly Json[]) => void;
}): ReactElement {
  const { value, disabled, m, onChange } = props;
  const list = useFunctionList();
  const free = functionNames(list).filter((name) => !value.some((g) => g["function"] === name));
  const setAlias = (at: number, alias: string) =>
    onChange(
      value.map((g, i) => {
        if (i !== at) {
          return g;
        }
        const { alias: _, ...rest } = g;
        return alias === "" ? rest : { ...rest, alias };
      }),
    );
  return (
    <fieldset className="flex flex-col gap-2">
      <legend className="text-label font-medium text-foreground">{m.functions}</legend>
      {value.length === 0 && <p className="text-body text-muted-foreground">{m.noFunctionGrants}</p>}
      <ul className="flex flex-col gap-2">
        {value.map((g, i) => {
          const name = String(g["function"] ?? "");
          return (
            <li key={String(g["id"] ?? i)} className="flex flex-wrap items-end gap-3">
              <span className="min-w-48 self-center font-mono text-body" dir="ltr">
                {name}
              </span>
              <Field label={m.functionAlias(name)} description={m.functionAliasHint}>
                <Input
                  dir="ltr"
                  value={typeof g["alias"] === "string" ? g["alias"] : ""}
                  disabled={disabled}
                  onChange={(e) => setAlias(i, e.target.value.trim())}
                />
              </Field>
              <Button
                variant="ghost"
                size="sm"
                disabled={disabled}
                aria-label={m.removeFunction(name)}
                onClick={() => onChange(value.filter((_, at) => at !== i))}
              >
                {m.remove}
              </Button>
            </li>
          );
        })}
      </ul>
      {free.length > 0 ? (
        <div className="w-80">
          <Select
            key={value.length}
            label={m.addFunction}
            placeholder={m.addFunction}
            disabled={disabled}
            options={free.map((name) => ({ value: name, label: name }))}
            onValueChange={(name) => onChange([...value, { id: uuidv7(), function: name }])}
          />
        </div>
      ) : (
        <p className="text-caption text-muted-foreground">{list === "pending" ? m.loading : m.noMoreFunctions}</p>
      )}
    </fieldset>
  );
}

/** The form of one plugin: a local draft, validated and written through the plugin's edit session (STU-063). */
function GrantsForm({ m }: { readonly m: SecurityMessages }): ReactElement | null {
  const i18n = useLingui().i18n;
  const { value } = usePluginJson();
  const [draft, setDraft] = useState<GrantsDraft | undefined>(undefined);
  const seeded = useRef(false);
  useEffect(() => {
    if (value !== undefined && !seeded.current) {
      seeded.current = true;
      setDraft(grantsOf(value));
    }
  }, [value]);
  const state = useCommit(value === undefined || draft === undefined ? undefined : withGrants(value, draft), "grants");
  if (draft === undefined) {
    return null;
  }
  const set = (change: Partial<GrantsDraft>) => setDraft({ ...draft, ...change });
  return (
    <div className="flex flex-col gap-4">
      <FunctionGrants
        value={draft.functions}
        disabled={!state.canEdit}
        m={m}
        onChange={(functions) => set({ functions })}
      />
      <DeviceApiChoices value={draft.deviceApis} disabled={!state.canEdit} onChange={(v) => set({ deviceApis: v })} />
      <Field label={m.networkDomains} description={m.networkDomainsHint}>
        <Textarea
          dir="ltr"
          spellCheck={false}
          value={draft.domains}
          disabled={!state.canEdit}
          onChange={(e) => set({ domains: e.target.value })}
        />
      </Field>
      <CommitBar state={state} m={dataMessages(i18n)} d={designerMessages(i18n)} />
    </div>
  );
}

function ChosenPlugin({ m }: { readonly m: SecurityMessages }): ReactElement {
  const { app, plugin } = useDataContext();
  const plugins = usePluginChoices(app).data ?? [{ id: plugin, key: plugin, name: plugin }];
  const navigate = useNavigate();
  return (
    <>
      <div className="w-56">
        <Select
          label={m.plugin}
          options={plugins.map((p) => ({ value: p.id, label: p.name }))}
          value={plugin}
          onValueChange={(next) =>
            void navigate({ to: ".", resetScroll: false, search: (prev: object) => ({ ...prev, plugin: next }) })
          }
        />
      </div>
      <GrantsForm key={plugin} m={m} />
    </>
  );
}

/**
 * What each plugin asks for (SEC-080, STU-115): the `capabilities` of its document. The app's own list, on the
 * capability grants page, still decides: a plugin that asks for more than the app approves is not released.
 */
export function PluginGrantsPage(): ReactElement {
  const m = securityMessages(useLingui().i18n);
  return (
    <Frame
      id="plugin-grants-title"
      nav={<SecurityTabs />}
      title={m.pluginGrantsTitle}
      caption={m.pluginGrantsCaption}
      loading={false}
      failed={false}
    >
      <DataScope shell={(content) => <div>{content}</div>}>
        <ChosenPlugin m={m} />
      </DataScope>
    </Frame>
  );
}
