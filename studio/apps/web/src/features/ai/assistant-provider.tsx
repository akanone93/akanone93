// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { create } from "@bufbuild/protobuf";
import { createClient } from "@connectrpc/connect";
import { AiService, type Document, DocumentSchema } from "@plux/api";
import { useQuery } from "@tanstack/react-query";
import { createContext, type ReactElement, type ReactNode, useContext, useEffect, useMemo, useState } from "react";
import { useStore } from "zustand";
import { useApp } from "../../lib/use-app.tsx";
import { CanEditContext, flushed, PreviewedContents, useCanEdit, useEditSession } from "../editor/editor-provider.tsx";
import type { JsonValue } from "../editor/json-patch.ts";
import { Assistant, type AssistantState } from "./assistant.ts";
import { type Documents, kindOf, pluginFolders, pluginOf } from "./model.ts";

const AssistantContext = createContext<Assistant | null>(null);

/** Whether the canvas shows the changes of a proposal rather than the draft. */
const showsChanges = (s: AssistantState) =>
  s.shown === "after" && (s.phase === "running" || s.phase === "ready") && Object.keys(s.documents).length > 0;

const encoder = new TextEncoder();
const bytesOf = (content: JsonValue) => encoder.encode(JSON.stringify(content));

/**
 * The assistant of one plugin's canvas (AI-005), around everything that shows or edits its documents. While the canvas
 * shows proposed changes, readers of the documents get those, and nothing can be edited: what is seen is not the draft.
 */
export function AssistantProvider(props: {
  readonly appId: string;
  readonly pluginId: string;
  readonly children: ReactNode;
}): ReactElement {
  const { appId, pluginId } = props;
  const { session } = useApp();
  const edit = useEditSession();
  const canEdit = useCanEdit();
  const [assistant] = useState(
    () => new Assistant({ transport: session.transport, appId, pluginId, saved: () => flushed(edit) }),
  );
  useEffect(() => () => assistant.dispose(), [assistant]);
  const previewing = useStore(assistant.store, showsChanges);
  const accepting = useStore(assistant.store, (s) => s.busy === "accept");
  const documents = useStore(assistant.store, (s) => s.documents);
  const contents = useMemo(() => {
    if (!previewing) {
      return undefined;
    }
    const there = Object.entries(documents).filter((e): e is [string, JsonValue] => e[1] !== null);
    return Object.fromEntries(there);
  }, [previewing, documents]);
  return (
    <AssistantContext value={assistant}>
      <PreviewedContents value={contents}>
        <CanEditContext value={canEdit && !previewing && !accepting}>{props.children}</CanEditContext>
      </PreviewedContents>
    </AssistantContext>
  );
}

/** The assistant of the open canvas. */
export function useAssistant(): Assistant {
  const assistant = useContext(AssistantContext);
  if (assistant === null) {
    throw new Error("useAssistant outside AssistantProvider");
  }
  return assistant;
}

/** Selects from the assistant's state. */
export function useAssistantState<T>(selector: (state: AssistantState) => T): T {
  return useStore(useAssistant().store, selector);
}

/** Whether the canvas shows the changes of a proposal rather than the draft. */
export function useShowsChanges(): boolean {
  return useAssistantState(showsChanges);
}

/** A document as the canvas holds it. */
type Held = Document & { readonly parsed?: unknown };

/**
 * `list` with the proposed documents in place of the ones they change, and the new ones after them: for a plugin's
 * list those of that plugin, for the project's (`pluginId` undefined) all of them.
 */
export function withProposed<D extends Held>(
  list: readonly D[],
  proposed: Documents,
  pluginId: string | undefined,
): readonly (D | Held)[] {
  const known = new Set(list.map((d) => d.path));
  const folders = pluginFolders(list);
  const added = Object.entries(proposed).flatMap(([path, content]) => {
    const owner = pluginOf(path, folders);
    if (content === null || known.has(path) || (pluginId !== undefined && owner !== pluginId)) {
      return [];
    }
    const doc = create(DocumentSchema, { path, kind: kindOf(content), pluginId: owner, content: bytesOf(content) });
    return [{ ...doc, parsed: content }];
  });
  return [
    ...list.flatMap((d) => {
      const content = proposed[d.path];
      return content === undefined
        ? [d]
        : content === null
          ? []
          : [{ ...d, parsed: content, content: bytesOf(content) }];
    }),
    ...added,
  ];
}

/** A document list as the canvas shows it: with the proposed changes while they are previewed, else as it is. */
export function useShownDocuments<D extends Held>(
  list: readonly D[] | undefined,
  pluginId?: string,
): readonly (D | Held)[] | undefined {
  const proposed = useAssistantState((s) => (showsChanges(s) ? s.documents : undefined));
  return useMemo(
    () => (list === undefined || proposed === undefined ? list : withProposed(list, proposed, pluginId)),
    [list, proposed, pluginId],
  );
}

/** Which tasks the person can use on the app, and why not the others (AI-001, AI-041). */
export function useAiAvailability(appId: string) {
  const { session } = useApp();
  return useQuery({
    queryKey: ["ai-availability", appId],
    enabled: appId !== "",
    queryFn: () => createClient(AiService, session.transport).getAiAvailability({ appId }),
  });
}
