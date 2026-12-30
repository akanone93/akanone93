// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { type AiModel, type AiProvider, AiProviderService } from "@plux/api";
import { Button, Dialog, Field, Input } from "@plux/ui";
import { FieldGroup } from "@plux/ui/components/field";
import { type FormEvent, type ReactElement, useState } from "react";
import { useMessages } from "../../lib/steady.ts";
import { aiAdminMessages } from "./ai-admin.messages.ts";
import { Refused } from "./ai-parts.tsx";
import { tokensOf } from "./ai-setup.ts";
import { useRpc, useRun } from "./use-admin.ts";

/**
 * Adds a model of a provider, which the server then tests, or changes the name and the context window of one: another
 * model of the provider is another entry, with a test of its own (AI-001).
 */
export function ModelForm({
  wide,
  provider,
  model,
  onClose,
}: {
  readonly wide: boolean;
  readonly provider: AiProvider;
  /** The model to change; undefined to add one. */
  readonly model: AiModel | undefined;
  readonly onClose: () => void;
}): ReactElement {
  const m = useMessages(aiAdminMessages);
  const rpc = useRpc(AiProviderService);
  const { run, error } = useRun();
  const [id, setId] = useState(model?.model ?? "");
  const [name, setName] = useState(model === undefined || model.name === model.model ? "" : model.name);
  const [context, setContext] = useState(
    model === undefined || model.contextTokens === 0 ? "" : `${model.contextTokens}`,
  );
  const [tried, setTried] = useState(false);
  const [busy, setBusy] = useState(false);
  const contextTokens = tokensOf(context);
  const named = /^\S+$/.test(id.trim());
  const submit = async (event: FormEvent) => {
    event.preventDefault();
    setTried(true);
    if (busy || !named || contextTokens === undefined) {
      return;
    }
    const [its, shown] = [id.trim(), name.trim()];
    setBusy(true);
    const saved = await run(() =>
      model === undefined
        ? rpc.createAiModel({ providerId: provider.id, model: its, name: shown, contextTokens, installationWide: wide })
        : rpc.updateAiModel({ id: model.id, name: shown === "" ? its : shown, contextTokens, installationWide: wide }),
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
      title={model === undefined ? m.modelAdd : m.modelEdit}
      description={provider.name}
      labels={{ close: m.close }}
    >
      <form noValidate onSubmit={(e) => void submit(e)}>
        <FieldGroup>
          {model === undefined && (
            <Field label={m.model} description={m.modelHint} error={tried && !named ? m.modelMissing : undefined}>
              <Input
                dir="ltr"
                value={id}
                autoComplete="off"
                spellCheck={false}
                onChange={(e) => setId(e.target.value)}
              />
            </Field>
          )}
          <Field label={m.modelName} description={m.modelNameHint}>
            <Input value={name} autoComplete="off" onChange={(e) => setName(e.target.value)} />
          </Field>
          <Field
            label={m.context}
            description={m.contextHint}
            error={tried && contextTokens === undefined ? m.contextInvalid : undefined}
          >
            <Input
              dir="ltr"
              inputMode="numeric"
              value={context}
              autoComplete="off"
              onChange={(e) => setContext(e.target.value)}
            />
          </Field>
          <Refused error={error} />
          <div className="flex justify-end gap-2">
            <Button type="button" variant="secondary" onClick={onClose}>
              {m.cancel}
            </Button>
            <Button type="submit" loading={busy} loadingLabel={m.saving}>
              {model === undefined ? m.modelAdd : m.save}
            </Button>
          </div>
        </FieldGroup>
      </form>
    </Dialog>
  );
}
