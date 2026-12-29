// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import type { ReactElement } from "react";
import { useCanEdit, useEditor, useEditSession } from "../editor/editor-provider.tsx";
import { FoldCard } from "../panels/fold.tsx";
import { channelMessages } from "./channels.messages.ts";
import { Commit, Toggle } from "./fields.tsx";
import { setSetting, smsSegments, USSD } from "./model.ts";

/**
 * A plugin on USSD (STU-138, CHN-007): whether the channel offers it, its menu entry, the pages left out or shown only
 * there, and its SMS templates with a segment counter for each language (STU-148).
 */

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const ussd = (d: unknown): Obj => {
  const c = isObj(d) ? d["channels"] : undefined;
  const u = isObj(c) ? c[USSD] : undefined;
  return isObj(u) ? u : {};
};
const str = (v: unknown): string => (typeof v === "string" ? v : "");

interface Doc {
  readonly path: string;
  readonly kind: string;
  readonly content: Uint8Array;
}

/** The messages of a translation key, by language, from the app's translation documents. */
function translated(app: readonly Omit<Doc, "path">[], id: string): readonly (readonly [string, string])[] {
  return app.flatMap((d) => {
    if (d.kind !== "translations") {
      return [];
    }
    const json = JSON.parse(new TextDecoder().decode(d.content)) as { locale?: string; messages?: Obj };
    const text = json.messages?.[id];
    return typeof text === "string" ? [[str(json.locale), text] as const] : [];
  });
}

export function PluginChannels({
  documents,
  appDocuments,
}: {
  readonly documents: readonly Doc[];
  readonly appDocuments: readonly Omit<Doc, "path">[];
}): ReactElement | null {
  const m = channelMessages(useLingui().i18n);
  const session = useEditSession();
  const canEdit = useCanEdit();
  const docs = useEditor((s) => s.docs);
  const plugin = documents.find((d) => d.kind === "plugin");
  if (plugin === undefined) {
    return null;
  }
  const content = (path: string): Obj => {
    const c: unknown = docs[path]?.content;
    return isObj(c) ? c : {};
  };
  const own = content(plugin.path);
  const settings = ussd(own);
  const on = settings["enabled"] === true;
  const edit = (path: string, field: string, recipe: (d: Obj) => void) =>
    session.edit(path, recipe, { group: `channel:${path}:${field}:${Date.now()}` });
  const templates = Array.isArray(own["smsTemplates"]) ? own["smsTemplates"].filter(isObj) : [];
  return (
    <FoldCard id="plugin-channel" icon="device-mobile" title={m.section} bodyClassName="flex flex-col gap-2">
      {!canEdit && <p className="text-caption text-muted-foreground">{m.readOnly}</p>}
      <Toggle
        label={m.enabled}
        checked={on}
        disabled={!canEdit}
        onChange={(v) =>
          edit(plugin.path, "enabled", (d) => {
            setSetting(d, "enabled", v);
          })
        }
      />
      {on && (
        <>
          {(settings["label"] === undefined || typeof settings["label"] === "string") && (
            <Commit
              label={m.pluginLabel}
              value={str(settings["label"])}
              readOnly={!canEdit}
              onCommit={(t) => edit(plugin.path, "label", (d) => setSetting(d, "label", t))}
            />
          )}
          <h4 className="text-caption font-medium">{m.pages}</h4>
          {documents
            .filter((d) => d.kind === "page")
            .map((d) => {
              const page = content(d.path);
              const name = str(page["title"]) || str(page["key"]);
              return (
                <div key={d.path} className="flex flex-col gap-1">
                  <Toggle
                    label={m.excludePage(name)}
                    checked={ussd(page)["exclude"] === true}
                    disabled={!canEdit}
                    onChange={(v) => edit(d.path, "exclude", (p) => setSetting(p, "exclude", v))}
                  />
                  <Toggle
                    label={m.onlyPage(name)}
                    checked={ussd(page)["only"] === true}
                    disabled={!canEdit}
                    onChange={(v) => edit(d.path, "only", (p) => setSetting(p, "only", v))}
                  />
                </div>
              );
            })}
        </>
      )}
      {templates.length > 0 && <h4 className="text-caption font-medium">{m.templates}</h4>}
      {templates.map((t, i) => {
        const text = t["text"];
        const key = str(t["key"]);
        const ref = isObj(text) && typeof text["$t"] === "string" ? text["$t"] : undefined;
        const counter = (value: string) => {
          const s = smsSegments(value);
          return m.segments(s.segments, s.length);
        };
        return (
          <div key={key} className="flex flex-col gap-1">
            {typeof text === "string" ? (
              <>
                <Commit
                  label={m.templateText(key)}
                  value={text}
                  readOnly={!canEdit}
                  onCommit={(value) =>
                    edit(plugin.path, `template:${key}`, (d) => {
                      const list = d["smsTemplates"];
                      const item = Array.isArray(list) ? list[i] : undefined;
                      if (isObj(item)) {
                        item["text"] = value;
                      }
                    })
                  }
                />
                <span className="text-caption text-muted-foreground">{counter(text)}</span>
              </>
            ) : (
              <>
                <span className="text-body">
                  {m.templateText(key)}: {m.bound}
                </span>
                {ref !== undefined &&
                  translated(appDocuments, ref).map(([locale, value]) => {
                    const s = smsSegments(value);
                    return (
                      <span key={locale} className="text-caption text-muted-foreground">
                        {m.segmentsIn(locale, s.segments, s.length)}
                      </span>
                    );
                  })}
              </>
            )}
          </div>
        );
      })}
    </FoldCard>
  );
}
