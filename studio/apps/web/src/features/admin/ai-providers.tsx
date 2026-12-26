// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { timestampDate } from "@bufbuild/protobuf/wkt";
import { useLingui } from "@lingui/react";
import { type AiModel, AiModelTest, type AiProvider, AiProviderService } from "@plux/api";
import { AlertDialog, Icon, Menu, StatusPill } from "@plux/ui";
import { Badge } from "@plux/ui/components/badge";
import { Button } from "@plux/ui/components/button";
import { Card, CardAction, CardContent, CardDescription, CardHeader, CardTitle } from "@plux/ui/components/card";
import { Item, ItemActions, ItemContent, ItemDescription, ItemGroup, ItemTitle } from "@plux/ui/components/item";
import { Spinner } from "@plux/ui/components/spinner";
import { type ReactElement, useState } from "react";
import { PageEmpty } from "../../components/page.tsx";
import { useMessages } from "../../lib/steady.ts";
import { type AiAdminMessages, aiAdminMessages } from "./ai-admin.messages.ts";
import { ModelForm } from "./ai-model-form.tsx";
import { type AiSetup, Refused } from "./ai-parts.tsx";
import { ProviderForm } from "./ai-provider-form.tsx";
import { useRpc, useRun } from "./use-admin.ts";

/** The dialog that is open: a form, or the question before something is removed. */
type Open =
  | { readonly kind: "provider"; readonly provider?: AiProvider }
  | { readonly kind: "model"; readonly provider: AiProvider; readonly model?: AiModel }
  | { readonly kind: "removeProvider"; readonly provider: AiProvider }
  | { readonly kind: "removeModel"; readonly model: AiModel };

/**
 * The providers with their models: what each model can do and why its test failed. An organisation changes its own;
 * those the installation offers it are shown as they are (AI-001).
 */
export function Providers({ wide, setup }: { readonly wide: boolean; readonly setup: AiSetup }): ReactElement {
  const m = useMessages(aiAdminMessages);
  const rpc = useRpc(AiProviderService);
  const { run, error } = useRun();
  const [open, setOpen] = useState<Open>();
  const close = () => setOpen(undefined);
  const add = (
    <Button onClick={() => setOpen({ kind: "provider" })}>
      <Icon name="plus" data-icon="inline-start" />
      {m.providerAdd}
    </Button>
  );
  return (
    <section aria-label={m.providers} className="flex flex-col gap-5">
      <h2>{m.providers}</h2>
      <Refused error={error} />
      {setup.providers.length === 0 ? (
        <PageEmpty text={m.providersEmpty} icon="sparkle" action={add} />
      ) : (
        <>
          {setup.providers.map((p) => (
            <ProviderCard
              key={p.id}
              provider={p}
              wide={wide}
              own={p.installation === wide}
              onOpen={setOpen}
              onTest={(id) => void run(() => rpc.testAiModel({ id, installationWide: wide }))}
            />
          ))}
          <div>{add}</div>
        </>
      )}
      {open?.kind === "provider" && <ProviderForm wide={wide} provider={open.provider} onClose={close} />}
      {open?.kind === "model" && <ModelForm wide={wide} provider={open.provider} model={open.model} onClose={close} />}
      {open?.kind === "removeProvider" && (
        <RemoveQuestion
          name={open.provider.name}
          body={m.providerRemoveBody}
          onClose={close}
          onConfirm={() => void run(() => rpc.deleteAiProvider({ id: open.provider.id, installationWide: wide }))}
        />
      )}
      {open?.kind === "removeModel" && (
        <RemoveQuestion
          name={open.model.name}
          body={m.modelRemoveBody}
          onClose={close}
          onConfirm={() => void run(() => rpc.deleteAiModel({ id: open.model.id, installationWide: wide }))}
        />
      )}
    </section>
  );
}

function RemoveQuestion(p: {
  readonly name: string;
  readonly body: string;
  readonly onClose: () => void;
  readonly onConfirm: () => void;
}): ReactElement {
  const m = useMessages(aiAdminMessages);
  return (
    <AlertDialog
      open={true}
      onOpenChange={(open) => !open && p.onClose()}
      title={m.providerRemoveTitle(p.name)}
      description={p.body}
      labels={{ cancel: m.cancel, confirm: m.remove }}
      onConfirm={p.onConfirm}
    />
  );
}

/** Whose a provider is, whether data leaves the installation for it, and whether it is used. */
function ProviderBadges({ provider, wide }: { readonly provider: AiProvider; readonly wide: boolean }): ReactElement {
  const m = useMessages(aiAdminMessages);
  return (
    <>
      {provider.installation && !wide && <Badge variant="secondary">{m.ofInstallation}</Badge>}
      <Badge variant="outline">{provider.local ? m.local : m.external}</Badge>
      {!provider.enabled && <StatusPill status="neutral" label={m.off} />}
    </>
  );
}

function ProviderCard({
  provider,
  wide,
  own,
  onOpen,
  onTest,
}: {
  readonly provider: AiProvider;
  readonly wide: boolean;
  /** Whether this page may change it: an organisation cannot change what the installation offers. */
  readonly own: boolean;
  readonly onOpen: (open: Open) => void;
  readonly onTest: (modelId: string) => void;
}): ReactElement {
  const m = useMessages(aiAdminMessages);
  const offered = provider.offeredToAll ? m.offeredAll : m.offeredSome(provider.offeredTo.length);
  return (
    <Card role="group" aria-label={provider.name}>
      <CardHeader>
        <CardTitle className="flex flex-wrap items-center gap-2">
          {provider.name}
          <ProviderBadges provider={provider} wide={wide} />
        </CardTitle>
        <CardDescription className="flex flex-wrap gap-x-3">
          <bdi className="font-mono break-all" dir="ltr">
            {provider.baseUrl}
          </bdi>
          {own && <span>{provider.credentialHint === "" ? m.keyNone : m.keyStored(provider.credentialHint)}</span>}
          {wide && <span>{offered}</span>}
        </CardDescription>
        {own && (
          <CardAction>
            <Menu
              trigger={
                <Button variant="ghost" size="icon" aria-label={m.providerMenu(provider.name)}>
                  <Icon name="dots-three" />
                </Button>
              }
              entries={[
                {
                  kind: "item",
                  id: "edit",
                  label: m.edit,
                  icon: "pencil-simple",
                  onSelect: () => onOpen({ kind: "provider", provider }),
                },
                {
                  kind: "item",
                  id: "remove",
                  label: m.remove,
                  icon: "trash",
                  danger: true,
                  onSelect: () => onOpen({ kind: "removeProvider", provider }),
                },
              ]}
            />
          </CardAction>
        )}
      </CardHeader>
      <CardContent className="flex flex-col gap-3">
        {provider.models.length === 0 ? (
          <p className="text-muted-foreground">{m.modelsEmpty}</p>
        ) : (
          <ItemGroup aria-label={m.modelsOf(provider.name)}>
            {provider.models.map((model) => (
              <ModelRow
                key={model.id}
                model={model}
                own={own}
                onEdit={() => onOpen({ kind: "model", provider, model })}
                onRemove={() => onOpen({ kind: "removeModel", model })}
                onTest={() => onTest(model.id)}
              />
            ))}
          </ItemGroup>
        )}
        {own && (
          <div>
            <Button
              variant="outline"
              size="sm"
              aria-label={m.modelAddTo(provider.name)}
              onClick={() => onOpen({ kind: "model", provider })}
            >
              <Icon name="plus" data-icon="inline-start" />
              {m.modelAdd}
            </Button>
          </div>
        )}
      </CardContent>
    </Card>
  );
}

/** What the test found out about a model, in words. */
function abilitiesOf(model: AiModel, m: AiAdminMessages): readonly string[] {
  const { strict, schema, json, text, images, estimated } = m.abilities;
  const format = { strict, schema, json, text }[model.format];
  return [
    ...(format === undefined ? [] : [format]),
    ...(model.images ? [images] : []),
    ...(format !== undefined && !model.reportsUsage ? [estimated] : []),
  ];
}

function TestState({ test }: { readonly test: AiModelTest }): ReactElement {
  const m = useMessages(aiAdminMessages);
  switch (test) {
    case AiModelTest.PASSED:
      return <StatusPill status="success" label={m.passed} />;
    case AiModelTest.FAILED:
      return <StatusPill status="danger" label={m.failed} />;
    case AiModelTest.TESTING:
      return (
        <Badge variant="secondary" role="status">
          <Spinner />
          {m.testing}
        </Badge>
      );
    default:
      return <StatusPill status="neutral" label={m.untested} />;
  }
}

function ModelRow({
  model,
  own,
  onEdit,
  onRemove,
  onTest,
}: {
  readonly model: AiModel;
  readonly own: boolean;
  readonly onEdit: () => void;
  readonly onRemove: () => void;
  readonly onTest: () => void;
}): ReactElement {
  const { i18n } = useLingui();
  const m = useMessages(aiAdminMessages);
  const tested =
    model.testedAt === undefined
      ? []
      : [
          m.testedAt(
            new Intl.DateTimeFormat(i18n.locale, { dateStyle: "medium", timeStyle: "short" }).format(
              timestampDate(model.testedAt),
            ),
          ),
        ];
  const facts = [
    model.contextTokens === 0
      ? m.contextUnknown
      : m.contextOf(new Intl.NumberFormat(i18n.locale).format(model.contextTokens)),
    ...abilitiesOf(model, m),
    ...tested,
  ];
  return (
    <Item variant="outline" size="sm" role="listitem">
      <ItemContent>
        <ItemTitle>
          {model.name}
          <TestState test={model.test} />
        </ItemTitle>
        <ItemDescription className="line-clamp-none">
          {model.name !== model.model && (
            <>
              <bdi className="font-mono break-all" dir="ltr">
                {model.model}
              </bdi>
              {" · "}
            </>
          )}
          {facts.join(" · ")}
        </ItemDescription>
        {model.test === AiModelTest.FAILED && (
          <p className="text-sm text-destructive">{`${model.testCode} ${model.testMessage}`.trim()}</p>
        )}
      </ItemContent>
      {own && (
        <ItemActions>
          <Menu
            trigger={
              <Button variant="ghost" size="icon" aria-label={m.providerMenu(model.name)}>
                <Icon name="dots-three" />
              </Button>
            }
            entries={[
              {
                kind: "item",
                id: "test",
                label: m.test,
                icon: "flask",
                disabled: model.test === AiModelTest.TESTING,
                onSelect: onTest,
              },
              { kind: "item", id: "edit", label: m.edit, icon: "pencil-simple", onSelect: onEdit },
              { kind: "item", id: "remove", label: m.remove, icon: "trash", danger: true, onSelect: onRemove },
            ]}
          />
        </ItemActions>
      )}
    </Item>
  );
}
