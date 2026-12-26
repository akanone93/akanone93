// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import type { Document } from "@plux/api";
import { AlertDialog, Button, Icon, TypeTag } from "@plux/ui";
import { useQueryClient } from "@tanstack/react-query";
import { useNavigate, useParams } from "@tanstack/react-router";
import { type ReactElement, useMemo, useState } from "react";
import { withReason } from "../../components/refusal.tsx";
import { flushed, useCanEdit, useContents, useEditSession, useLock } from "../editor/editor-provider.tsx";
import { pluginCanvasMessages } from "../plugin-canvas/plugin-canvas.messages.ts";
import { pluginDocumentsKey, projectDocumentsKey } from "../plugin-canvas/use-plugin-documents.ts";
import {
  BlockedDeletePanel,
  buildWhereUsed,
  checkTypeDelete,
  type DeleteCheck,
  isBlocked,
  projectOf,
  renameType,
  type Use,
  useChangeSets,
} from "../safety/index.ts";
import { RenameTypeDialog, TypeDialog } from "./type-dialog.tsx";
import { putType, removeType, type TypeInfo, takenTypeNames, typesOf } from "./type-model.ts";
import { typesMessages } from "./types.messages.ts";

/** The editor of a part of a plugin's or the app's document. */
export type TypeUser = "state" | "data" | "db" | "json";

const EDITORS: Readonly<Record<string, TypeUser>> = { state: "state", dataSources: "data", collections: "db" };

type Open =
  | { readonly kind: "new" }
  | { readonly kind: "edit" | "rename" | "delete"; readonly type: TypeInfo }
  | { readonly kind: "blocked"; readonly check: DeleteCheck };

/**
 * The types a plugin declares, in the Editors pane, or the app's, on the app canvas (SCH-010): made and edited in a
 * form, renamed with every type expression that names them as one change set, and deleted only while nothing uses them
 * (STU-072). They are edited by the session of the canvas, under its lock.
 */
export function TypesSection(props: {
  readonly appId: string;
  /** The plugin that declares the types; "" for the app. */
  readonly pluginId: string;
  /** The documents of that plugin or the app's own, and the whole project's for where a type is used. */
  readonly documents: readonly Document[] | undefined;
  readonly project: readonly Document[] | undefined;
  readonly editorSessionId: string;
  /** Opens the editor of a part of the document that declares the types, where a use of one is. */
  readonly onOpenEditor: (editor: TypeUser) => void;
  /** Opens a flow of the plugin, which can answer with a type. */
  readonly onOpenFlow?: (path: string) => void;
}): ReactElement {
  const { i18n } = useLingui();
  const m = typesMessages(i18n);
  const { appId, pluginId, documents, project } = props;
  const { org = "" } = useParams({ strict: false }) as { readonly org?: string };
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const session = useEditSession();
  const lock = useLock();
  const canEdit = useCanEdit();
  const local = useContents();
  const [open, setOpen] = useState<Open | undefined>(undefined);
  const editing = useMemo(() => ({ pluginId, lock, edit: session }), [pluginId, lock, session]);
  const applyChanges = useChangeSets(appId, props.editorSessionId, editing);
  const docs = useMemo(
    () =>
      projectOf(documents, project, pluginId).map((d) => {
        const edited = local[d.path];
        return edited === undefined ? d : { ...d, json: edited };
      }),
    [documents, project, pluginId, local],
  );
  const home = docs.find((d) => d.pluginId === pluginId && d.kind === (pluginId === "" ? "app" : "plugin"));
  const types = useMemo(() => typesOf(home?.json), [home]);
  const taken = useMemo(() => takenTypeNames(docs, pluginId), [docs, pluginId]);
  const declared = useMemo(() => {
    const app = typesOf(docs.find((d) => d.kind === "app")?.json);
    return [...new Set([...types, ...app].map((t) => t.name))].sort((a, b) => a.localeCompare(b, "en"));
  }, [docs, types]);
  const close = () => setOpen(undefined);
  // Where a type is used is only known with every plugin of the app.
  const known = canEdit && project !== undefined;

  const write = (recipe: ReturnType<typeof putType>) => {
    if (home !== undefined) {
      session.edit(home.path, recipe, { group: `types:${crypto.randomUUID()}` });
    }
    close();
  };
  const rename = async (from: string, to: string) => {
    const pm = pluginCanvasMessages(i18n);
    // What is typed but not saved yet is part of the documents the change set tests, so it is saved first.
    await flushed(session);
    const saved = projectOf(
      queryClient.getQueryData<Document[]>(pluginDocumentsKey(appId, pluginId)),
      queryClient.getQueryData<Document[]>(projectDocumentsKey(appId)),
      pluginId,
    );
    const result = await applyChanges(renameType(saved, buildWhereUsed(saved), pluginId, from, to));
    if (!result.ok) {
      return withReason(pm.changeRefused, result.error);
    }
    close();
    return undefined;
  };
  const askDelete = (type: TypeInfo) => {
    const check = checkTypeDelete(buildWhereUsed(docs), pluginId, type.name);
    setOpen(isBlocked(check) ? { kind: "blocked", check } : { kind: "delete", type });
  };
  const goTo = (use: Use) => {
    const type = use.pluginId === pluginId && use.pointer.startsWith("/types/") ? use.fromId : undefined;
    const user = types.find((t) => t.name === type);
    if (user !== undefined) {
      setOpen({ kind: "edit", type: user });
      return;
    }
    close();
    if (use.path === home?.path) {
      props.onOpenEditor(EDITORS[use.pointer.split("/")[1] ?? ""] ?? "json");
    } else if (use.pluginId === pluginId && use.path.endsWith(".graph.json")) {
      props.onOpenFlow?.(use.path);
    } else if (use.pluginId === "") {
      void navigate({ to: "/o/$org/apps/$app", params: { org, app: appId } });
    } else {
      void navigate({
        to: "/o/$org/apps/$app/plugins/$plugin",
        params: { org, app: appId, plugin: use.pluginId },
        search: { focus: use.fromId },
      });
    }
  };

  return (
    <section aria-label={m.heading} className="flex flex-col gap-1">
      <div className="flex items-center gap-2 ps-0.5">
        <h4 className="flex-1 text-xs font-semibold text-muted-foreground">
          {m.heading} <span className="sheet-count">{types.length}</span>
        </h4>
        <Button
          size="sm"
          variant="ghost"
          disabled={!canEdit || home === undefined}
          onClick={() => setOpen({ kind: "new" })}
        >
          <Icon name="plus" />
          {m.newType}
        </Button>
      </div>
      {types.length === 0 && <p className="prop-note">{m.none}</p>}
      <ul className="flex flex-col">
        {types.map((t) => (
          <li key={t.name} className="flex items-center">
            <button
              type="button"
              className="sheet-item min-w-0 flex-1"
              aria-label={m.edit(t.name)}
              disabled={!canEdit}
              onClick={() => setOpen({ kind: "edit", type: t })}
            >
              <Icon name={t.kind === "enum" ? "list" : "braces"} size="pill" />
              <span className="min-w-0 flex-1 truncate text-start font-mono text-xs" dir="ltr">
                {t.name}
              </span>
              <TypeTag>{t.kind === "enum" ? m.enumKind : m.object}</TypeTag>
            </button>
            <Button
              size="sm"
              variant="ghost"
              aria-label={m.rename(t.name)}
              disabled={!known}
              onClick={() => setOpen({ kind: "rename", type: t })}
            >
              <Icon name="pencil-simple" />
            </Button>
            <Button
              size="sm"
              variant="ghost"
              aria-label={m.remove(t.name)}
              disabled={!known}
              onClick={() => askDelete(t)}
            >
              <Icon name="trash" />
            </Button>
          </li>
        ))}
      </ul>
      {(open?.kind === "new" || open?.kind === "edit") && (
        <TypeDialog
          key={open.kind === "edit" ? open.type.name : ""}
          type={open.kind === "edit" ? open.type : undefined}
          taken={taken}
          declared={declared}
          onSave={(declaration) => write(putType(declaration))}
          onClose={close}
        />
      )}
      {open?.kind === "rename" && (
        <RenameTypeDialog
          name={open.type.name}
          taken={taken}
          onConfirm={(to) => rename(open.type.name, to)}
          onClose={close}
        />
      )}
      {open?.kind === "delete" && (
        <AlertDialog
          open
          onOpenChange={(o) => !o && close()}
          title={m.deleteTitle(open.type.name)}
          description={m.deleteText}
          labels={{ cancel: m.cancel, confirm: m.deleteAction }}
          onConfirm={() => write(removeType(open.type.name))}
        />
      )}
      {open?.kind === "blocked" && (
        <BlockedDeletePanel open check={open.check} onNavigate={goTo} onOpenChange={(o) => !o && close()} />
      )}
    </section>
  );
}
