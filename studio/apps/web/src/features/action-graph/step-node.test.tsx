// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, expect, test } from "bun:test";
import { I18nProvider } from "@lingui/react";
import { createStudioI18n } from "@plux/i18n";
import { type PxlBackend, PxlService } from "@plux/validator";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { type NodeProps, ReactFlowProvider } from "@xyflow/react";
import { type ReactElement, useState } from "react";
import { loadSourceCatalogue } from "../../test-harness.tsx";
import { actionGraphMessages } from "./action-graph.messages.ts";
import { GraphContext, type GraphContextValue } from "./graph-context.ts";
import { buildCatalogue, type Step } from "./graph-model.ts";
import { StepNode } from "./step-node.tsx";

afterEach(cleanup);

const location = { kind: "inline", path: "pages/home.page.json", nodeId: "btn", event: "onPressed" } as const;
const { i18n } = createStudioI18n({ load: async () => loadSourceCatalogue(), pseudo: false });
i18n.loadAndActivate({ locale: "en", messages: loadSourceCatalogue() });
const m = actionGraphMessages(i18n);
const backend = { pxl: async () => ({ type: "", diagnostics: [], items: [] }) } as unknown as PxlBackend;
const source = { service: new PxlService(backend), scope: async () => "{}" };

/** One step on its own, whose inputs are kept as the document keeps them. */
function Graph(): ReactElement {
  const [doc, setDoc] = useState({
    root: { id: "btn", events: { onPressed: { steps: [{ id: "a", action: "showToast", input: {} }] as Step[] } } },
  });
  const value: GraphContextValue = {
    steps: doc.root.events.onPressed.steps,
    catalogue: buildCatalogue(),
    names: {},
    canEdit: true,
    m,
    apply: (recipe) =>
      setDoc((d) => {
        const next = structuredClone(d);
        recipe(next);
        return next;
      }),
    problems: new Map(),
    pxlSource: () => source,
    dropEntry: () => undefined,
    location,
  };
  return (
    <I18nProvider i18n={i18n}>
      <ReactFlowProvider>
        <GraphContext.Provider value={value}>
          <StepNode {...({ id: "a" } as NodeProps)} />
        </GraphContext.Provider>
      </ReactFlowProvider>
    </I18nProvider>
  );
}

test("[STU-065] an input just switched to PXL keeps its editor, and so the focus, after the first character", async () => {
  render(<Graph />);
  fireEvent.click(screen.getAllByRole("button", { name: "PXL expression" })[0] as HTMLElement);
  const editor = await screen.findByLabelText("message: PXL expression", { selector: ".cm-content" });
  const { EditorView } = await import("@codemirror/view");
  const view = EditorView.findFromDOM(editor);
  view?.dispatch({ changes: { from: 0, insert: "p" } });
  expect(await screen.findByLabelText("message: PXL expression")).toBe(editor);
  view?.dispatch({ changes: { from: 0, to: 1, insert: "" } });
  expect(await screen.findByLabelText("message: PXL expression")).toBe(editor);
});
