// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { AiProviderService, AiProviders, type GetAiPolicyResponse } from "@plux/api";
import { Button, Icon } from "@plux/ui";
import { Alert, AlertDescription, AlertTitle } from "@plux/ui/components/alert";
import {
  FieldContent,
  FieldDescription,
  FieldLabel,
  FieldLegend,
  Field as FieldRow,
  FieldSet,
  FieldTitle,
} from "@plux/ui/components/field";
import { RadioGroup, RadioGroupItem } from "@plux/ui/components/radio-group";
import { type FormEvent, type ReactElement, useId, useState } from "react";
import { PageStatus } from "../../components/page.tsx";
import { useMessages } from "../../lib/steady.ts";
import { aiAdminMessages } from "./ai-admin.messages.ts";
import { Refused, useAiSetup } from "./ai-parts.tsx";
import { Providers } from "./ai-providers.tsx";
import { type Missing, missingFor } from "./ai-setup.ts";
import { Tasks } from "./ai-tasks.tsx";
import { Usage } from "./ai-usage.tsx";
import { Frame } from "./parts.tsx";
import { useAdminQuery, useOrgId, useRpc, useRun } from "./use-admin.ts";

/** Whether AI can be used, and if not the first thing to put right. */
function State({ missing }: { readonly missing: Missing | undefined }): ReactElement {
  const m = useMessages(aiAdminMessages);
  return (
    <Alert role="status">
      <Icon name={missing === undefined ? "check-circle" : "info"} />
      <AlertTitle>{missing === undefined ? m.ready : m.notReady}</AlertTitle>
      <AlertDescription>{missing === undefined ? m.readyBody : m.missing[missing]}</AlertDescription>
    </Alert>
  );
}

/** What the organisation allows: nothing, models inside the installation, or any provider (AI-040). */
function Policy({ policy }: { readonly policy: GetAiPolicyResponse }): ReactElement {
  const m = useMessages(aiAdminMessages);
  const id = useId();
  const rpc = useRpc(AiProviderService);
  const { run, error } = useRun();
  const [busy, setBusy] = useState(false);
  // Until somebody chooses, an organisation has no AI.
  const now = policy.providers === AiProviders.UNSPECIFIED ? AiProviders.OFF : policy.providers;
  const [chosen, setChosen] = useState<AiProviders>();
  const value = chosen ?? now;
  const submit = async (event: FormEvent) => {
    event.preventDefault();
    setBusy(true);
    if (await run(() => rpc.setAiPolicy({ providers: value }))) {
      setChosen(undefined);
    }
    setBusy(false);
  };
  const choices = [
    { value: AiProviders.OFF, title: m.policyOff, body: m.policyOffBody },
    { value: AiProviders.LOCAL, title: m.policyLocal, body: m.policyLocalBody },
    { value: AiProviders.ANY, title: m.policyAny, body: m.policyAnyBody },
  ];
  return (
    <form onSubmit={(e) => void submit(e)} className="flex flex-col gap-4">
      <FieldSet>
        <FieldLegend id={id}>{m.policy}</FieldLegend>
        <RadioGroup
          aria-labelledby={id}
          value={String(value)}
          onValueChange={(v) => setChosen(choices.find((c) => String(c.value) === v)?.value)}
          className="gap-3 @2xl/main:grid-cols-3"
        >
          {choices.map((c) => (
            <FieldLabel key={c.value}>
              <FieldRow orientation="horizontal">
                <FieldContent>
                  <FieldTitle>{c.title}</FieldTitle>
                  <FieldDescription>{c.body}</FieldDescription>
                </FieldContent>
                <RadioGroupItem value={String(c.value)} aria-label={c.title} />
              </FieldRow>
            </FieldLabel>
          ))}
        </RadioGroup>
      </FieldSet>
      <Refused error={error} />
      <div>
        <Button type="submit" disabled={value === now} loading={busy} loadingLabel={m.saving}>
          {m.save}
        </Button>
      </div>
    </form>
  );
}

/** The providers and the tasks of a scope, with the states of reading them: the server wants a recent step-up. */
export function AiSetupSections({
  wide,
  setup,
}: {
  readonly wide: boolean;
  readonly setup: ReturnType<typeof useAiSetup>;
}): ReactElement {
  const m = useMessages(aiAdminMessages);
  if (setup.data === undefined) {
    return (
      <PageStatus
        loading={setup.isPending}
        failed={setup.isError}
        error={setup.error}
        labels={{ loading: m.loading, loadFailed: m.loadFailed }}
      />
    );
  }
  return (
    <>
      <Providers wide={wide} setup={setup.data} />
      {setup.data.providers.some((p) => p.models.length > 0) && <Tasks wide={wide} setup={setup.data} />}
    </>
  );
}

/**
 * AI in an organisation: whether it can be used and what is missing, what the organisation allows, its providers and
 * models, which model does which task, and what was used (AI-001, AI-040, AI-041).
 */
export function AiPage(): ReactElement {
  const m = useMessages(aiAdminMessages);
  const rpc = useRpc(AiProviderService);
  const policy = useAdminQuery(["ai-policy", useOrgId()], () => rpc.getAiPolicy({}));
  const setup = useAiSetup(false);
  return (
    <Frame
      id="admin-ai"
      title={m.title}
      caption={m.caption}
      loading={policy.isPending}
      failed={policy.isError}
      error={policy.error}
    >
      {policy.data !== undefined && (
        <>
          {(setup.data !== undefined || !policy.data.enabled) && (
            <State missing={missingFor(policy.data, setup.data)} />
          )}
          <Policy policy={policy.data} />
        </>
      )}
      <AiSetupSections wide={false} setup={setup} />
      <Usage />
    </Frame>
  );
}
