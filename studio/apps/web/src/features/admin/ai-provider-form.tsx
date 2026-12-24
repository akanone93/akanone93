// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { type AiProvider, AiProviderService, InstallationService } from "@plux/api";
import { Button, Dialog, Field, Input } from "@plux/ui";
import { Checkbox } from "@plux/ui/components/checkbox";
import { FieldGroup, FieldLabel, FieldLegend, Field as FieldRow, FieldSet } from "@plux/ui/components/field";
import { Switch } from "@plux/ui/components/switch";
import { type FormEvent, type ReactElement, useId, useState } from "react";
import { isKey, isName, keyFromName } from "../../lib/keys.ts";
import { useMessages } from "../../lib/steady.ts";
import { aiAdminMessages } from "./ai-admin.messages.ts";
import { Refused } from "./ai-parts.tsx";
import { hostOf } from "./ai-setup.ts";
import { useAdminQuery, useRpc, useRun } from "./use-admin.ts";

interface Draft {
  readonly name: string;
  readonly key: string;
  /** Whether the person typed the key, so that the name no longer suggests it. */
  readonly keyTyped: boolean;
  readonly baseUrl: string;
  readonly credential: string;
  readonly clearCredential: boolean;
  readonly enabled: boolean;
  readonly offeredToAll: boolean;
  readonly offeredTo: readonly string[];
}

function draftOf(provider: AiProvider | undefined): Draft {
  return {
    name: provider?.name ?? "",
    key: provider?.key ?? "",
    keyTyped: false,
    baseUrl: provider?.baseUrl ?? "",
    credential: "",
    clearCredential: false,
    enabled: provider?.enabled ?? true,
    offeredToAll: provider?.offeredToAll ?? false,
    offeredTo: provider?.offeredTo ?? [],
  };
}

type Wrong = Readonly<Partial<Record<"name" | "key" | "baseUrl" | "credential", true>>>;

/** What the form can tell without the server, which stays the authority. */
function wrongIn(draft: Draft, provider: AiProvider | undefined): Wrong {
  const moved =
    provider !== undefined &&
    provider.credentialHint !== "" &&
    draft.credential === "" &&
    !draft.clearCredential &&
    hostOf(draft.baseUrl) !== hostOf(provider.baseUrl);
  return {
    ...(!isName(draft.name) && { name: true }),
    ...(provider === undefined && !isKey(draft.key) && { key: true }),
    ...(!(/^https?:/i.test(draft.baseUrl.trim()) && hostOf(draft.baseUrl) !== "") && { baseUrl: true }),
    ...(moved && { credential: true }),
  };
}

/**
 * Adds a provider or changes one (AI-001). The key goes to the server once, which stores it encrypted and returns its
 * last characters only; the form forgets it when it closes. An installation's provider also says which organisations
 * may use it.
 */
export function ProviderForm({
  wide,
  provider,
  onClose,
}: {
  readonly wide: boolean;
  /** The provider to change; undefined to add one. */
  readonly provider: AiProvider | undefined;
  readonly onClose: () => void;
}): ReactElement {
  const m = useMessages(aiAdminMessages);
  const rpc = useRpc(AiProviderService);
  const { run, error } = useRun();
  const [draft, setDraft] = useState(() => draftOf(provider));
  const [tried, setTried] = useState(false);
  const [busy, setBusy] = useState(false);
  const wrong = wrongIn(draft, provider);
  const set = (change: Partial<Draft>) => setDraft((d) => ({ ...d, ...change }));
  const say = (field: keyof Wrong, text: string) => (tried && wrong[field] === true ? text : undefined);
  const submit = async (event: FormEvent) => {
    event.preventDefault();
    setTried(true);
    if (busy || Object.keys(wrong).length > 0) {
      return;
    }
    const spec = {
      name: draft.name.trim(),
      baseUrl: draft.baseUrl.trim(),
      credential: draft.credential,
      clearCredential: draft.clearCredential,
      enabled: draft.enabled,
      offeredToAll: draft.offeredToAll,
      offeredTo: draft.offeredToAll ? [] : [...draft.offeredTo],
    };
    setBusy(true);
    const saved = await run(() =>
      provider === undefined
        ? rpc.createAiProvider({ key: draft.key, spec, installationWide: wide })
        : rpc.updateAiProvider({ id: provider.id, spec, installationWide: wide }),
    );
    setBusy(false);
    if (saved) {
      onClose();
    }
  };
  return (
    <Dialog
      open={true}
      onOpenChange={(open) => !open && onClose()}
      title={provider === undefined ? m.providerAdd : m.providerEdit}
      labels={{ close: m.close }}
    >
      <form noValidate onSubmit={(e) => void submit(e)}>
        <FieldGroup>
          <Field label={m.name} error={say("name", m.nameMissing)}>
            <Input
              value={draft.name}
              autoComplete="off"
              onChange={(e) =>
                set({
                  name: e.target.value,
                  ...(provider === undefined && !draft.keyTyped && { key: keyFromName(e.target.value) }),
                })
              }
            />
          </Field>
          {provider === undefined && (
            <Field label={m.key} description={m.keyHint} error={say("key", m.keyHint)}>
              <Input
                value={draft.key}
                autoComplete="off"
                spellCheck={false}
                onChange={(e) => set({ key: e.target.value, keyTyped: true })}
              />
            </Field>
          )}
          <Field label={m.url} description={m.urlHint} error={say("baseUrl", m.urlInvalid)}>
            <Input
              type="url"
              dir="ltr"
              value={draft.baseUrl}
              autoComplete="off"
              spellCheck={false}
              placeholder="https://api.example.com/v1"
              onChange={(e) => set({ baseUrl: e.target.value })}
            />
          </Field>
          <Credential
            draft={draft}
            hint={provider?.credentialHint ?? ""}
            error={say("credential", m.credentialMoved)}
            set={set}
          />
          <InUse checked={draft.enabled} onChange={(enabled) => set({ enabled })} />
          {wide && <Offered draft={draft} set={set} />}
          <Refused error={error} />
          <div className="flex justify-end gap-2">
            <Button type="button" variant="secondary" onClick={onClose}>
              {m.cancel}
            </Button>
            <Button type="submit" loading={busy} loadingLabel={m.saving}>
              {provider === undefined ? m.providerAdd : m.save}
            </Button>
          </div>
        </FieldGroup>
      </form>
    </Dialog>
  );
}

type SetDraft = (change: Partial<Draft>) => void;

function Credential(p: {
  readonly draft: Draft;
  /** The last characters of the stored key; empty without one. */
  readonly hint: string;
  readonly error: string | undefined;
  readonly set: SetDraft;
}): ReactElement {
  const m = useMessages(aiAdminMessages);
  const id = useId();
  return (
    <>
      <Field
        label={m.credential}
        description={p.hint === "" ? m.credentialHint : m.credentialKeep(p.hint)}
        error={p.error}
      >
        <Input
          type="password"
          dir="ltr"
          autoComplete="off"
          spellCheck={false}
          disabled={p.draft.clearCredential}
          value={p.draft.credential}
          onChange={(e) => p.set({ credential: e.target.value })}
        />
      </Field>
      {p.hint !== "" && (
        <FieldRow orientation="horizontal">
          <Checkbox
            id={id}
            checked={p.draft.clearCredential}
            onCheckedChange={(v) => p.set({ clearCredential: v === true, ...(v === true && { credential: "" }) })}
          />
          <FieldLabel htmlFor={id}>{m.credentialClear}</FieldLabel>
        </FieldRow>
      )}
    </>
  );
}

function InUse(p: { readonly checked: boolean; readonly onChange: (on: boolean) => void }): ReactElement {
  const m = useMessages(aiAdminMessages);
  const id = useId();
  return (
    <FieldRow orientation="horizontal">
      <Switch id={id} checked={p.checked} onCheckedChange={p.onChange} />
      <FieldLabel htmlFor={id}>{m.enabled}</FieldLabel>
    </FieldRow>
  );
}

/** Which organisations may use a provider of the installation: every one, or those chosen. */
function Offered({ draft, set }: { readonly draft: Draft; readonly set: SetDraft }): ReactElement {
  const m = useMessages(aiAdminMessages);
  const id = useId();
  const installation = useRpc(InstallationService);
  const organisations = useAdminQuery(["ai-organisations"], () => installation.listInstallationOrganizations({}));
  return (
    <FieldSet>
      <FieldLegend variant="label">{m.offeredTo}</FieldLegend>
      <FieldGroup className="gap-2">
        <FieldRow orientation="horizontal">
          <Checkbox id={id} checked={draft.offeredToAll} onCheckedChange={(v) => set({ offeredToAll: v === true })} />
          <FieldLabel htmlFor={id}>{m.everyOrganisation}</FieldLabel>
        </FieldRow>
        {!draft.offeredToAll &&
          organisations.data?.organizations.map((o) => (
            <FieldRow key={o.id} orientation="horizontal">
              <Checkbox
                id={`${id}-${o.id}`}
                checked={draft.offeredTo.includes(o.id)}
                onCheckedChange={(v) =>
                  set({
                    offeredTo: v === true ? [...draft.offeredTo, o.id] : draft.offeredTo.filter((x) => x !== o.id),
                  })
                }
              />
              <FieldLabel htmlFor={`${id}-${o.id}`}>{o.name}</FieldLabel>
            </FieldRow>
          ))}
      </FieldGroup>
    </FieldSet>
  );
}
