// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import type { Document } from "@plux/api";
import { AlertDialog, Button, Icon, TypeTag } from "@plux/ui";
import { useQueryClient } from "@tanstack/react-query";
import { useNavigate, useParams } from "@tanstack/react-router";
import { type ReactElement, useMemo, useState } from "react";
import { withReason } from "../../components/refusal.tsx";
import { aiMessages } from "../ai/index.ts";
import { flushed, useCanEdit, useContents, useEditSession, useLock } from "../editor/editor-provider.tsx";
import { pluginCanvasMessages } from "../plugin-canvas/plugin-canvas.messages.ts";
import { pluginDocumentsKey, projectDocumentsKey } from "../plugin-canvas/use-plugin-documents.ts";
import {
  BlockedDeletePanel,
  buildWhereUsed,
  checkFlowDelete,
  type DeleteCheck,
  isBlocked,
  projectOf,
  renameFlow,
  type Use,
  useChangeSets,
} from "../safety/index.ts";
import { FlowDialog } from "./flow-dialog.tsx";
import { createFlow, type FlowInfo, type FlowUse, flowsOf, graphKeys } from "./flow-model.ts";
import { flowsMessages } from "./flows.messages.ts";

export interface FlowsSectionProps {
  /** The plugin's documents, and the whole app's for where a flow is used. */
  readonly documents: readonly Document[] | undefined;
  readonly appDocuments: readonly Document[] | undefined;
  readonly editorSessionId: string;
  /** Opens the action graph editor on a flow's document. */
  readonly onOpenFlow: (path: string) => void;
  /** Opens the assistant to change a flow, or without one to make a new flow (AI-010). */
  readonly onAskAi?: (flow?: Pick<FlowInfo, "path" | "key">) => void;
}

type Open =
  | { readonly kind: "new" }
  | { readonly kind: "rename" | "delete"; readonly flow: FlowInfo }
  | { readonly kind: "blocked"; readonly check: DeleteCheck };

/**
 * The plugin's named flows in the Editors pane (STU-065, ACT-061): each opens in the action graph editor, is renamed
 * with every `callFlow` that names it as one change set, and is deleted only while nothing uses it (STU-072).
 */
export function FlowsSection(props: FlowsSectionProps): ReactElement {
  const { i18n } = useLingui();
  const m = flowsMessages(i18n);
  const pm = pluginCanvasMessages(i18n);
  const ai = aiMessages(i18n);
  const { onAskAi } = props;
  const {
    org = "",
    app = "",
    plugin = "",
  } = useParams({ strict: false }) as {
    org?: string;
    app?: string;
    plugin?: string;
  };
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const session = useEditSession();
  const lock = useLock();
  const canEdit = useCanEdit();
  // Where a flow is called is only known with every plugin of the app.
  const known = canEdit && props.appDocuments !== undefined;
  const local = useContents();
  const [open, setOpen] = useState<Open | undefined>(undefined);
  const [refused, setRefused] = useState<string | undefined>(undefined);
  const editing = useMemo(() => ({ pluginId: plugin, lock, edit: session }), [plugin, lock, session]);
  const applyChanges = useChangeSets(app, props.editorSessionId, editing);
  const docs = useMemo(
    () =>
      projectOf(props.documents, props.appDocuments, plugin).map((d) => {
        const edited = local[d.path];
        return edited === undefined ? d : { ...d, json: edited };
      }),
    [props.documents, props.appDocuments, plugin, local],
  );
  const own = useMemo(() => docs.filter((d) => d.pluginId === plugin), [docs, plugin]);
  const flows = useMemo(() => flowsOf(own), [own]);
  const pluginPath = own.find((d) => d.kind === "plugin")?.path;
  const close = () => setOpen(undefined);

  const create = async (key: string, use: FlowUse) => {
    if (pluginPath === undefined) {
      return pm.writeFailed;
    }
    const made = await createFlow(session, pluginPath, key, use, crypto.randomUUID());
    if (!made.ok) {
      return made.reason === "offline" ? pm.offline : pm.writeFailed;
    }
    close();
    props.onOpenFlow(made.path);
    return undefined;
  };

  const rename = async (flow: FlowInfo, key: string) => {
    // What is typed but not saved yet is part of the documents the change set tests, so it is saved first.
    await flushed(session);
    const saved = projectOf(
      queryClient.getQueryData<Document[]>(pluginDocumentsKey(app, plugin)),
      queryClient.getQueryData<Document[]>(projectDocumentsKey(app)),
      plugin,
    );
    const result = await applyChanges(renameFlow(saved, buildWhereUsed(saved), flow.id, key));
    if (!result.ok) {
      return withReason(pm.changeRefused, result.error);
    }
    session.forget(flow.path);
    close();
    return undefined;
  };

  const askDelete = (flow: FlowInfo) => {
    const check = checkFlowDelete(buildWhereUsed(docs), flow.id);
    setRefused(undefined);
    setOpen(isBlocked(check) ? { kind: "blocked", check } : { kind: "delete", flow });
  };
  const remove = async (flow: FlowInfo) => {
    close();
    await flushed(session);
    const gone = await session.remove(flow.path);
    if (!gone.ok) {
      setRefused(gone.reason === "offline" ? pm.offline : pm.writeFailed);
      return;
    }
    await Promise.all([
      queryClient.invalidateQueries({ queryKey: pluginDocumentsKey(app, plugin) }),
      queryClient.invalidateQueries({ queryKey: projectDocumentsKey(app) }),
    ]);
  };

  const goTo = (use: Use) => {
    close();
    const flow = flows.find((f) => f.path === use.path);
    if (flow !== undefined) {
      props.onOpenFlow(flow.path);
    } else if (use.pluginId === "") {
      void navigate({ to: "/o/$org/apps/$app", params: { org, app } });
    } else {
      void navigate({
        to: "/o/$org/apps/$app/plugins/$plugin",
        params: { org, app, plugin: use.pluginId },
        search: { focus: use.fromId },
      });
    }
  };

  return (
    <section aria-label={m.heading} className="flex flex-col gap-1">
      <div className="flex items-center gap-2 ps-0.5">
        <h4 className="flex-1 text-xs font-semibold text-muted-foreground">
          {m.heading} <span className="sheet-count">{flows.length}</span>
        </h4>
        <Button size="sm" variant="ghost" disabled={!canEdit} onClick={() => setOpen({ kind: "new" })}>
          <Icon name="plus" />
          {m.newFlow}
        </Button>
        {onAskAi !== undefined && (
          <Button size="sm" variant="ghost" aria-label={ai.flowWithAi} onClick={() => onAskAi()}>
            <Icon name="sparkle" />
          </Button>
        )}
      </div>
      {flows.length === 0 && <p className="prop-note">{m.none}</p>}
      <ul className="flex flex-col">
        {flows.map((f) => (
          <li key={f.id} className="flex items-center">
            <button
              type="button"
              className="sheet-item min-w-0 flex-1"
              aria-label={m.open(f.key)}
              onClick={() => props.onOpenFlow(f.path)}
            >
              <Icon name="flow-arrow" size="pill" />
              <span className="min-w-0 flex-1 truncate text-start font-mono text-xs">{f.key}</span>
              {f.guard && <TypeTag>{m.guard}</TypeTag>}
            </button>
            {onAskAi !== undefined && (
              <Button size="sm" variant="ghost" aria-label={ai.editFlowWithAi(f.key)} onClick={() => onAskAi(f)}>
                <Icon name="sparkle" />
              </Button>
            )}
            <Button
              size="sm"
              variant="ghost"
              aria-label={m.rename(f.key)}
              disabled={!known}
              onClick={() => setOpen({ kind: "rename", flow: f })}
            >
              <Icon name="pencil-simple" />
            </Button>
            <Button
              size="sm"
              variant="ghost"
              aria-label={m.remove(f.key)}
              disabled={!known}
              onClick={() => askDelete(f)}
            >
              <Icon name="trash" />
            </Button>
          </li>
        ))}
      </ul>
      {refused !== undefined && (
        <p role="alert" className="text-caption text-destructive">
          {refused}
        </p>
      )}
      {open?.kind === "new" && <FlowDialog taken={graphKeys(own)} onConfirm={create} onClose={close} />}
      {open?.kind === "rename" && (
        <FlowDialog
          renaming={open.flow.key}
          taken={graphKeys(own)}
          onConfirm={(key) => rename(open.flow, key)}
          onClose={close}
        />
      )}
      {open?.kind === "delete" && (
        <AlertDialog
          open
          onOpenChange={(o) => !o && close()}
          title={m.deleteTitle(open.flow.key)}
          description={m.deleteText}
          labels={{ cancel: m.cancel, confirm: m.deleteAction }}
          onConfirm={() => void remove(open.flow)}
        />
      )}
      {open?.kind === "blocked" && (
        <BlockedDeletePanel open check={open.check} onNavigate={goTo} onOpenChange={(o) => !o && close()} />
      )}
    </section>
  );
}
