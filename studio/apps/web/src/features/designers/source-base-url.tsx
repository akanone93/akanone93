// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { Button, Field, Icon, Input } from "@plux/ui";
import { type ReactElement, useState } from "react";
import { type BaseUrl, useProblem, useSource } from "./source-context.tsx";
import { ChoiceField, Problem } from "./source-fields.tsx";
import { configOf, freeName } from "./source-model.ts";

const PATH = ["config", "baseUrl"];
const NAME = /^[a-z][A-Za-z0-9]*$/;

/** Whether a domain is one the plugin may reach: the same name, or under a "*." entry, as the compiler decides (SEC-080). */
export function domainAllowed(host: string, domains: readonly string[]): boolean {
  return domains.some((d) => (d.startsWith("*") ? host.endsWith(d.slice(1)) && host.length >= d.length : d === host));
}

/** `plugin.schema.json` › `capabilities.networkDomains`: the pattern and length of a domain a plugin declares. */
const DOMAIN = /^(\*\.)?[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)+$/;
const DOMAIN_LENGTH = 253;

/** Whether a plugin can declare a host as a domain: `localhost`, for one, it cannot. */
export const declarable = (host: string): boolean => host.length <= DOMAIN_LENGTH && DOMAIN.test(host);

const hostOf = (url: string): string | undefined => {
  try {
    const parsed = new URL(url);
    return parsed.protocol === "https:" && parsed.hostname !== "" ? parsed.hostname : undefined;
  } catch {
    return undefined;
  }
};

/** The hosts of a base URL the plugin does not declare yet, each once. */
export function refusedHosts(base: BaseUrl | undefined, domains: readonly string[]): string[] {
  const hosts = (base?.urls ?? []).map((u) => (u.url === undefined ? undefined : hostOf(u.url)));
  return [...new Set(hosts)].filter((h): h is string => h !== undefined && !domainAllowed(h, domains));
}

/** What the address fields are for: a new base URL, the addresses the chosen one still lacks, or all it has. */
type Mode = "new" | "fill" | "change";

/** The fields of a new base URL — the app variable that holds it and its address in each environment — or the addresses `of` a variable. */
function Addresses({
  mode,
  of,
  onClose,
}: {
  readonly mode: Mode;
  readonly of: BaseUrl | undefined;
  readonly onClose: () => void;
}): ReactElement {
  const { m, baseUrls, environments, addBaseUrl, set } = useSource();
  const taken = baseUrls.map((b) => b.name);
  const [typed, setTyped] = useState(() => freeName("apiUrl", taken));
  const [urls, setUrls] = useState<Readonly<Record<string, string>>>(() =>
    mode === "change" ? Object.fromEntries((of?.urls ?? []).map((u) => [u.key, u.url ?? ""])) : {},
  );
  const name = of?.name ?? typed;
  const fault =
    of !== undefined
      ? undefined
      : !NAME.test(typed)
        ? m.baseUrlNameBad
        : taken.includes(typed)
          ? m.baseUrlNameTaken
          : undefined;
  const lacks = mode === "fill" ? of?.urls.filter((u) => u.url === undefined).map((u) => u.key) : undefined;
  const title = { new: m.baseUrlNew, fill: m.baseUrlFill, change: m.baseUrlChange }[mode];
  return (
    <fieldset className="sheet-card-row">
      <legend className="px-1 text-sm font-medium">{title}</legend>
      <div className="sheet-fields">
        {of === undefined && (
          <Field label={m.baseUrlName} error={fault}>
            <Input dir="ltr" value={typed} onChange={(e) => setTyped(e.target.value)} />
          </Field>
        )}
        {environments
          .filter((e) => lacks === undefined || lacks.includes(e.key))
          .map((e) => (
            <Field key={e.key} label={m.baseUrlFor(e.name)}>
              <Input
                type="url"
                dir="ltr"
                value={urls[e.key] ?? ""}
                onChange={(event) => setUrls({ ...urls, [e.key]: event.target.value })}
              />
            </Field>
          ))}
      </div>
      <div className="flex gap-2">
        <Button
          size="sm"
          disabled={fault !== undefined || addBaseUrl === undefined}
          onClick={() => {
            const given = Object.entries(urls).map(([key, url]) => [key, url.trim() === "" ? undefined : url]);
            addBaseUrl?.(name, mode === "change" ? Object.fromEntries(given) : urls);
            set(PATH, name);
            onClose();
          }}
        >
          {of === undefined ? m.baseUrlAdd : m.baseUrlSet}
        </Button>
        <Button size="sm" variant="ghost" onClick={onClose}>
          {m.cancel}
        </Button>
      </div>
    </fieldset>
  );
}

/** Where an API is: the app variable with its address in each environment (DAT-003), a new one, and the domains it needs. */
export function BaseUrlField(): ReactElement {
  const { source, at, problems, m, baseUrls, domains, allowDomain, addBaseUrl, canEdit } = useSource();
  const [open, setOpen] = useState<Mode | undefined>(undefined);
  const name = configOf(source)["baseUrl"];
  const chosen = baseUrls.find((b) => b.name === name);
  // A source without a base URL is reported at its configuration, not at the property that is missing.
  const missing = name === undefined ? problems.find((p) => p.path === `/${at.join("/")}/config`)?.message : undefined;
  const fixed = !canEdit || addBaseUrl === undefined;
  const unset = useProblem(PATH) === undefined ? missing : undefined;
  const refused = refusedHosts(chosen, domains);
  return (
    <div className="flex flex-col gap-2">
      <ChoiceField
        path={PATH}
        label={m.baseUrl}
        help={baseUrls.length === 0 ? m.baseUrlNone : m.baseUrlHelp}
        placeholder={m.baseUrlChoose}
        options={baseUrls.map((b) => ({ value: b.name, label: b.name }))}
      />
      {chosen !== undefined && (
        <ul className="flex flex-col text-caption text-muted-foreground">
          {chosen.urls.map((u) => (
            <li key={u.environment}>{m.baseUrlIn(u.environment, u.url ?? m.baseUrlMissing)}</li>
          ))}
        </ul>
      )}
      <Problem text={unset} />
      <div className="flex flex-wrap gap-2">
        {open === undefined && chosen?.urls.some((u) => u.url === undefined) === true && (
          <Button size="sm" variant="secondary" disabled={fixed} onClick={() => setOpen("fill")}>
            {m.baseUrlFill}
          </Button>
        )}
        {open === undefined && chosen?.urls.some((u) => u.url !== undefined) === true && (
          <Button size="sm" variant="secondary" disabled={fixed} onClick={() => setOpen("change")}>
            <Icon name="pencil-simple" />
            {m.baseUrlChange}
          </Button>
        )}
        {open === undefined && (
          <Button size="sm" variant="secondary" disabled={fixed} onClick={() => setOpen("new")}>
            <Icon name="plus" />
            {m.baseUrlNew}
          </Button>
        )}
        {refused.filter(declarable).map((host) => (
          <Button key={host} size="sm" variant="secondary" disabled={!canEdit} onClick={() => allowDomain(host)}>
            <Icon name="shield" />
            {m.allowHost(host)}
          </Button>
        ))}
      </div>
      {refused
        .filter((host) => !declarable(host))
        .map((host) => (
          <p key={host} className="text-caption text-muted-foreground">
            {m.hostRefused(host)}
          </p>
        ))}
      {addBaseUrl === undefined && <p className="text-caption text-muted-foreground">{m.baseUrlNoApp}</p>}
      {open !== undefined && (
        <Addresses key={open} mode={open} of={open === "new" ? undefined : chosen} onClose={() => setOpen(undefined)} />
      )}
    </div>
  );
}
