// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { Field, Select } from "@plux/ui";
import { Alert, AlertDescription, AlertTitle } from "@plux/ui/components/alert";
import { Spinner } from "@plux/ui/components/spinner";
import type { ReactElement } from "react";
import { PageEmpty } from "../../components/page.tsx";
import { Refusal } from "../../components/refusal.tsx";
import { useDocumentValue } from "../designers/use-document.ts";
import { EditorProvider } from "../editor/editor-provider.tsx";
import { L10nSessionsProvider, useAppSession } from "../localisation/index.ts";
import { useAppDocuments } from "../plugin-canvas/use-plugin-documents.ts";
import { Frame } from "../ussd/parts.tsx";
import { useAppTarget } from "../ussd/route-fields.tsx";
import { ussdMessages } from "../ussd/ussd.messages.ts";
import { channelMessages } from "./channels.messages.ts";
import { USSD } from "./model.ts";

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const NONE = "-";

/** The actions that read or write device storage (the catalogue's `localDb` group and the key-value store). */
const storageActions = new Set([
  "dbDelete",
  "dbInsert",
  "dbQuery",
  "dbUpdate",
  "dbUpsert",
  "kvGet",
  "kvRemove",
  "kvSet",
]);

/** Whether a document stores on the device: by an action, or by state that outlives the screen (CHN-015). */
function usesStorage(value: unknown): boolean {
  if (Array.isArray(value)) {
    return value.some(usesStorage);
  }
  if (!isObj(value)) {
    return false;
  }
  const { action, persistence } = value;
  return (
    (typeof action === "string" && storageActions.has(action)) ||
    persistence === "persisted" ||
    persistence === "secure" ||
    Object.values(value).some(usesStorage)
  );
}

type Documents = ReturnType<typeof useAppDocuments>["data"];

/** The keys of the plugins that have at least one document that stores on the device. */
function storagePlugins(documents: Documents): string[] {
  const names = new Map<string, string>();
  const stores = new Set<string>();
  for (const d of documents ?? []) {
    if (d.pluginId === "") {
      continue;
    }
    if (d.kind === "plugin" && isObj(d.parsed)) {
      names.set(d.pluginId, String(d.parsed["key"] ?? d.pluginId));
    }
    if (usesStorage(d.parsed)) {
      stores.add(d.pluginId);
    }
  }
  return [...stores].map((id) => names.get(id) ?? id).sort();
}

/**
 * The one page where an app's user-data store is chosen: both modes explained, what depends on the choice, and that
 * switching moves no data. It edits the app document through the editor's pipeline (STU-146, CHN-015).
 */
export function UserDataPage(): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const { apps, target, setChosen } = useAppTarget();
  return (
    <Frame
      id="ussd-user-data"
      title={m.userDataTitle}
      caption={m.userDataCaption}
      loading={apps.isPending}
      error={apps.error}
    >
      {target.appId === "" ? (
        <PageEmpty text={m.noApps} />
      ) : (
        <>
          <Field label={m.app}>
            <Select
              label={m.app}
              options={(apps.data?.apps ?? []).map((a) => ({ value: a.id, label: a.name }))}
              value={target.appId}
              onValueChange={(appId) => setChosen({ ...target, appId })}
            />
          </Field>
          <Store key={target.appId} appId={target.appId} />
        </>
      )}
    </Frame>
  );
}

function Store({ appId }: { readonly appId: string }): ReactElement {
  const docs = useAppDocuments(appId);
  if (docs.isPending) {
    return <Spinner />;
  }
  if (docs.error !== null) {
    return <Refusal error={docs.error} />;
  }
  return (
    <L10nSessionsProvider appId={appId} documents={docs.data}>
      <EditorProvider appId={appId} pluginId="" documents={[]} hideBanner>
        <Choice documents={docs.data} />
      </EditorProvider>
    </L10nSessionsProvider>
  );
}

function Choice({ documents }: { readonly documents: Documents }): ReactElement | null {
  const m = ussdMessages(useLingui().i18n);
  const c = channelMessages(useLingui().i18n);
  const session = useAppSession();
  const { path, value } = useDocumentValue(documents, "app.json", session);
  if (path === undefined || value === undefined) {
    return null;
  }
  const channels = isObj(value["channels"]) ? value["channels"] : {};
  const settings = isObj(channels[USSD]) ? (channels[USSD] as Obj) : undefined;
  const canEdit = session?.canEdit === true;
  const users = storagePlugins(documents);
  const choose = (mode: string) =>
    session?.session.edit(
      path,
      (d) => {
        const all = d["channels"] as Obj;
        const ussd = all[USSD] as Obj;
        if (mode === NONE) {
          delete ussd["userData"];
        } else {
          ussd["userData"] = mode;
        }
      },
      { group: `channel:app:userData:${Date.now()}` },
    );
  return (
    <div className="flex flex-col gap-3">
      <ul className="list-disc ps-5 text-body">
        <li>{m.modePlux}</li>
        <li>{m.modeInstitution}</li>
      </ul>
      <Alert>
        <AlertTitle>{m.switchWarningTitle}</AlertTitle>
        <AlertDescription>{m.switchWarningBody}</AlertDescription>
      </Alert>
      {!canEdit && <p className="text-caption text-muted-foreground">{c.readOnly}</p>}
      {settings === undefined && <p className="text-caption text-muted-foreground">{m.userDataOff}</p>}
      <Field label={c.userData}>
        <Select
          label={c.userData}
          disabled={!canEdit || settings === undefined}
          value={typeof settings?.["userData"] === "string" ? (settings["userData"] as string) : NONE}
          options={[
            { value: NONE, label: c.userDataNone },
            { value: "plux", label: c.userDataPlux },
            { value: "institution", label: c.userDataInstitution },
          ]}
          onValueChange={choose}
        />
      </Field>
      <h2 className="text-label font-medium">{m.storageUsers}</h2>
      {users.length === 0 ? (
        <p className="text-caption text-muted-foreground">{m.storageUsersNone}</p>
      ) : (
        <ul className="list-disc ps-5 text-body">
          {users.map((name) => (
            <li key={name}>{name}</li>
          ))}
        </ul>
      )}
    </div>
  );
}
