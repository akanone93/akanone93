// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { Button, Select } from "@plux/ui";
import type { ReactElement } from "react";
import { useDocumentValue } from "../designers/use-document.ts";
import { EditorProvider } from "../editor/editor-provider.tsx";
import { L10nSessionsProvider, useAppSession } from "../localisation/index.ts";
import { useAppDocuments } from "../plugin-canvas/use-plugin-documents.ts";
import { channelMessages } from "./channels.messages.ts";
import { Commit, Toggle } from "./fields.tsx";
import { USSD } from "./model.ts";

/**
 * The app on USSD, in the app's settings: exactly the fields the app schema has in `channels.ussd` (CHN-006, CHN-015).
 * Delegates, short codes and gateways are run-time configuration, not part of the document.
 */

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const str = (v: unknown): string => (typeof v === "string" ? v : "");
const NONE = "-";

export function AppChannelsCard({ appId }: { readonly appId: string }): ReactElement {
  const docs = useAppDocuments(appId);
  return (
    <L10nSessionsProvider appId={appId} documents={docs.data}>
      <EditorProvider appId={appId} pluginId="" documents={[]} hideBanner>
        <Card documents={docs.data} />
      </EditorProvider>
    </L10nSessionsProvider>
  );
}

function Card({ documents }: { readonly documents: ReturnType<typeof useAppDocuments>["data"] }): ReactElement | null {
  const m = channelMessages(useLingui().i18n);
  const session = useAppSession();
  const { path, value } = useDocumentValue(documents, "app.json", session);
  if (path === undefined || value === undefined) {
    return null;
  }
  const canEdit = session?.canEdit === true;
  const channels = isObj(value["channels"]) ? value["channels"] : {};
  const settings = isObj(channels[USSD]) ? (channels[USSD] as Obj) : undefined;
  const write = (field: string, recipe: (ussd: Obj) => void) =>
    session?.session.edit(
      path,
      (d) => {
        const c = isObj(d["channels"]) ? (d["channels"] as Obj) : {};
        const u = isObj(c[USSD]) ? (c[USSD] as Obj) : {};
        recipe(u);
        c[USSD] = u;
        d["channels"] = c;
      },
      { group: `channel:app:${field}:${Date.now()}` },
    );
  const set = (key: string, v: unknown) =>
    write(key, (u) => {
      if (v === undefined || v === "") {
        delete u[key];
      } else {
        u[key] = v;
      }
    });
  const enable = (on: boolean) =>
    session?.session.edit(
      path,
      (d) => {
        if (on) {
          d["channels"] = { ...(isObj(d["channels"]) ? d["channels"] : {}), [USSD]: {} };
        } else {
          delete d["channels"];
        }
      },
      { group: `channel:app:enable:${Date.now()}` },
    );
  return (
    <section aria-labelledby="app-settings-ussd" className="settings-card flex flex-col gap-3">
      <div className="flex flex-col gap-1">
        <h2 id="app-settings-ussd" className="text-section">
          {m.appTitle}
        </h2>
        <p className="text-body text-muted-foreground">{m.appCaption}</p>
      </div>
      {!canEdit && <p className="text-caption text-muted-foreground">{m.readOnly}</p>}
      <Toggle label={m.appOn} checked={settings !== undefined} disabled={!canEdit} onChange={enable} />
      {settings !== undefined && (
        <>
          <Toggle
            label={m.ussdOnly}
            checked={settings["flutter"] === false}
            disabled={!canEdit}
            onChange={(v) => set("flutter", v ? false : undefined)}
          />
          {(settings["title"] === undefined || typeof settings["title"] === "string") && (
            <Commit
              label={m.menuTitle}
              value={str(settings["title"])}
              readOnly={!canEdit}
              onCommit={(t) => set("title", t)}
            />
          )}
          <Select
            label={m.userData}
            disabled={!canEdit}
            value={str(settings["userData"]) || NONE}
            options={[
              { value: NONE, label: m.userDataNone },
              { value: "plux", label: m.userDataPlux },
              { value: "institution", label: m.userDataInstitution },
            ]}
            onValueChange={(v) => set("userData", v === NONE ? undefined : v)}
          />
          <p className="text-caption text-muted-foreground">{m.userDataNote}</p>
          <Select
            label={m.slowCall}
            disabled={!canEdit}
            value={str(settings["slowCall"]) || "end"}
            options={[
              { value: "end", label: m.slowEnd },
              { value: "sms", label: m.slowSms },
            ]}
            onValueChange={(v) => set("slowCall", v)}
          />
          <Toggle
            label={m.consent}
            checked={settings["consent"] === true}
            disabled={!canEdit}
            onChange={(v) => set("consent", v || undefined)}
          />
          <Toggle
            label={m.handoff}
            checked={settings["handoff"] === true}
            disabled={!canEdit}
            onChange={(v) => set("handoff", v || undefined)}
          />
          <Commit
            label={m.appLink}
            value={str(settings["appLink"])}
            readOnly={!canEdit}
            onCommit={(t) => set("appLink", t)}
          />
          <HomeMenu
            menu={Array.isArray(settings["homeMenu"]) ? settings["homeMenu"].filter(isObj) : []}
            plugins={Array.isArray(value["plugins"]) ? value["plugins"].filter((p) => typeof p === "string") : []}
            documents={documents}
            canEdit={canEdit}
            set={(menu) => set("homeMenu", menu.length === 0 ? undefined : menu)}
          />
        </>
      )}
    </section>
  );
}

/** The home menu's entries (USSD-014): add a plugin, hide, move up or remove. */
function HomeMenu(p: {
  readonly menu: readonly Obj[];
  readonly plugins: readonly string[];
  readonly documents: ReturnType<typeof useAppDocuments>["data"];
  readonly canEdit: boolean;
  readonly set: (menu: Obj[]) => void;
}): ReactElement {
  const m = channelMessages(useLingui().i18n);
  const ids = new Map(
    (p.documents ?? []).flatMap((d) => {
      if (d.kind !== "plugin") {
        return [];
      }
      const json = JSON.parse(new TextDecoder().decode(d.content)) as { id?: string; key?: string };
      return [[str(json.key), str(json.id)] as const];
    }),
  );
  const nameOf = (e: Obj): string => {
    const key = [...ids].find(([, id]) => id === e["plugin"])?.[0];
    return str(e["label"]) || key || str(e["route"]);
  };
  const copy = () => p.menu.map((e) => ({ ...e }));
  return (
    <div className="flex flex-col gap-1">
      <h3 className="text-caption font-medium">{m.homeMenu}</h3>
      {p.menu.length === 0 && <p className="text-caption text-muted-foreground">{m.menuDefault}</p>}
      {p.menu.map((entry, i) => (
        <div key={`${str(entry["plugin"])}${str(entry["route"])}`} className="flex items-center gap-2">
          <Toggle
            label={m.menuHide(nameOf(entry))}
            checked={entry["hidden"] === true}
            disabled={!p.canEdit}
            onChange={(v) => {
              const next = copy();
              next[i] = { ...entry, hidden: v };
              p.set(next);
            }}
          />
          <Button
            size="sm"
            variant="ghost"
            disabled={!p.canEdit || i === 0}
            onClick={() => {
              const next = copy();
              next.splice(i - 1, 2, { ...entry }, { ...p.menu[i - 1] });
              p.set(next);
            }}
          >
            {m.menuUp(nameOf(entry))}
          </Button>
          <Button
            size="sm"
            variant="ghost"
            disabled={!p.canEdit}
            onClick={() => p.set(copy().filter((_, j) => j !== i))}
          >
            {m.menuRemove(nameOf(entry))}
          </Button>
        </div>
      ))}
      <div className="flex flex-wrap gap-1">
        {p.plugins
          .filter((key) => ids.has(key) && !p.menu.some((e) => e["plugin"] === ids.get(key)))
          .map((key) => (
            <Button
              key={key}
              size="sm"
              variant="secondary"
              disabled={!p.canEdit}
              onClick={() => p.set([...copy(), { plugin: ids.get(key) }])}
            >
              {m.menuAdd(key)}
            </Button>
          ))}
      </div>
    </div>
  );
}
