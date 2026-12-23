// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useParams } from "@tanstack/react-router";
import { useContext, useMemo } from "react";
import { whileOpen } from "../../lib/steady.ts";
import { useEditor } from "../editor/editor-provider.tsx";
import { InstancePreviewContext } from "../panels/instance-card.tsx";
import { documentJson } from "../plugin-canvas/plugin-model.ts";
import type { Validation } from "../problems/use-validation.ts";
import { ActionGraphOverlay, type GraphDocument } from "./action-graph-overlay.tsx";
import { extrasOf } from "./graph-model.ts";
import { useNativeActions } from "./use-native-actions.ts";

export interface ActionGraphHostProps {
  readonly open: boolean;
  readonly onClose: () => void;
  readonly documents: readonly GraphDocument[] | undefined;
  /** The whole app's documents: its own one declares the host events (HST-013). */
  readonly appDocuments?: readonly GraphDocument[] | undefined;
  /** The screen each node is in, and the document path of each screen: the selection names the page to open. */
  readonly screenOf: ReadonlyMap<string, string>;
  readonly pathOf: ReadonlyMap<string, string>;
  readonly validation: Validation;
  /** The named flow to edit instead of the selected widget's events. */
  readonly flowPath?: string | undefined;
  /** The component whose widgets' events to edit instead. */
  readonly componentPath?: string | undefined;
}

const NO_DOCUMENTS: readonly GraphDocument[] = [];

/** The action graph editor of the plugin canvas: it opens on the selected widget, or on a named flow, with the project's actions, functions and flows. */
export const ActionGraphHost = whileOpen(function ActionGraphHost(props: ActionGraphHostProps) {
  const { app } = useParams({ strict: false }) as { app?: string };
  const first = useEditor((st) => st.selection.ids[0]);
  const custom = useNativeActions(app ?? "");
  const instances = useContext(InstancePreviewContext);
  const documents = props.documents ?? NO_DOCUMENTS;
  const appDocument = props.appDocuments?.find((d) => d.path === "app.json");
  const extras = useMemo(
    () =>
      extrasOf(
        [...documents, ...(appDocument === undefined ? [] : [appDocument])].map((d) => documentJson(d)),
        custom,
      ),
    [documents, appDocument, custom],
  );
  const screen = first === undefined ? undefined : props.screenOf.get(first);
  const pagePath = screen === undefined ? undefined : props.pathOf.get(screen);
  const checked = props.validation.state === "done" ? props.validation : undefined;
  return (
    <ActionGraphOverlay
      open={props.open}
      onClose={props.onClose}
      documents={documents}
      pagePath={pagePath}
      nodeId={first}
      flowPath={props.flowPath}
      componentPath={props.componentPath}
      instanceEvents={instances?.eventsOf}
      extras={extras}
      validatePage={checked?.validatePage}
      language={checked?.language}
    />
  );
});
