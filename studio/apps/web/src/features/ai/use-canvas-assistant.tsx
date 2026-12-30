// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { Document } from "@plux/api";
import { Icon } from "@plux/ui";
import { Spinner } from "@plux/ui/components/spinner";
import {
  lazy,
  type ReactElement,
  type ReactNode,
  Suspense,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { type Command, useScopedCommands } from "../../lib/commands/index.ts";
import { useHandler, useKept, useMessages } from "../../lib/steady.ts";
import { useContents } from "../editor/editor-provider.tsx";
import type { ProposalOverlay } from "../plugin-canvas/interaction-overlay.tsx";
import type { PlacedScreen } from "../plugin-canvas/scene.ts";
import type { PreviewRender } from "../preview/switches.ts";
import { aiMessages } from "./ai.messages.ts";
import type { PromptTarget } from "./asking.ts";
import type { AskMode, Subject } from "./assistant.ts";
import { useAssistant, useAssistantState, useShowsChanges } from "./assistant-provider.tsx";
import { jsonOf, marksOf, nameOf, pageIdOf } from "./model.ts";

/** The pane's code, and the comparison's with its second canvas, load when they are first opened (STU-122). */
const AssistantPanel = lazy(() => import("./assistant-panel.tsx").then((m) => ({ default: m.AssistantPanel })));
const Comparison = lazy(() => import("./comparison.tsx"));

/** What the assistant reads of the canvas and does on it. */
export interface CanvasFacts {
  readonly appId: string;
  readonly pluginId: string;
  readonly editorSessionId: string;
  /** The screens as shown, with the proposed changes while they are previewed. */
  readonly screens: readonly PlacedScreen[];
  /** The plugin's documents in the draft. */
  readonly draft: readonly Document[] | undefined;
  /** The screen each node is on, and the document of each screen. */
  readonly screenOf: ReadonlyMap<string, string>;
  readonly pathOf: ReadonlyMap<string, string>;
  readonly selected: readonly string[];
  readonly look: PreviewRender;
  /** Selects a node and brings it into view; undefined for one that is not on the canvas. */
  readonly nodeAction: (id: string) => (() => void) | undefined;
  readonly showScreen: (id: string) => void;
  /** Opens the assistant's pane in the inspector. */
  readonly openPane: () => void;
  readonly ask: AskAssistant;
}

/** Opens the pane to ask for something, about `subject` when that is not the canvas's selection. */
export type AskAssistant = (mode: AskMode, subject?: Subject) => void;

/** What the canvas and its panes call to open the assistant for one kind of request. */
export function useAskAssistant(openPane: () => void): AskAssistant {
  const assistant = useAssistant();
  return useCallback(
    (mode, subject) => {
      assistant.setMode(mode, subject);
      openPane();
    },
    [assistant, openPane],
  );
}

export interface CanvasAssistant {
  /** The assistant's pane for the inspector. */
  readonly pane: ReactNode;
  /** The proposed changes to mark on the canvas. */
  readonly marks: ProposalOverlay | undefined;
  /** The hint and the comparison over the canvas. */
  readonly over: ReactNode;
}

/** What a change would be about: the selected widgets of one screen, or the whole screen when it is selected itself. */
export function targetOf(
  selected: readonly string[],
  screens: readonly PlacedScreen[],
  screenOf: ReadonlyMap<string, string>,
  pathOf: ReadonlyMap<string, string>,
): PromptTarget | undefined {
  // A plugin with one screen leaves nothing to choose.
  const only = selected.length === 0 && screens.length === 1 ? screens[0]?.id : undefined;
  const on = [...new Set(selected.flatMap((id) => screenOf.get(id) ?? []))];
  const id = only ?? on[0];
  const screen = screens.find((s) => s.id === id);
  const document = id === undefined ? undefined : pathOf.get(id);
  if (screen === undefined || document === undefined) {
    return undefined;
  }
  const whole = selected.length === 0 || selected.includes(screen.root?.id ?? "");
  return { document, nodeIds: whole ? [] : [...selected], screen: screen.title, spread: on.length > 1 };
}

const same = (a: unknown, b: unknown): boolean => JSON.stringify(a) === JSON.stringify(b);

/** The document whose data sources mock data is for: the screen in hand when it has some of its own, or the plugin. */
export function dataOf(
  target: PromptTarget | undefined,
  documents: readonly Pick<Document, "path" | "content">[],
  edited: Readonly<Record<string, unknown>>,
): Subject | undefined {
  const manifest = documents.find((d) => d.path === "plugin.json" || d.path.endsWith("/plugin.json"))?.path;
  for (const path of [target?.document, manifest]) {
    const stored = documents.find((d) => d.path === path)?.content;
    const content = path === undefined ? undefined : (edited[path] ?? (stored && jsonOf(stored)));
    const sources = typeof content === "object" && content !== null && "dataSources" in content && content.dataSources;
    if (path !== undefined && Array.isArray(sources) && sources.length > 0) {
      return { document: path, name: path === target?.document ? target.screen : (nameOf(content) ?? path) };
    }
  }
  return undefined;
}

/** Brings the first new screen of a proposal into view, once per proposal, as soon as it is on the canvas. */
function useFollowNewScreen(facts: CanvasFacts): void {
  const { screens, draft } = facts;
  const shows = useShowsChanges();
  const proposal = useAssistantState((s) => s.proposal?.id);
  const documents = useAssistantState((s) => s.documents);
  const followed = useRef<string | undefined>(undefined);
  const showScreen = useHandler(facts.showScreen);
  useEffect(() => {
    if (!shows || proposal === undefined || followed.current === proposal) {
      return;
    }
    const known = new Set((draft ?? []).map((d) => d.path));
    const added = Object.entries(documents).flatMap(([path, d]) => (known.has(path) ? [] : (pageIdOf(d) ?? [])));
    const target = screens.find((s) => added.includes(s.id));
    if (target !== undefined) {
      followed.current = proposal;
      showScreen(target.id);
    }
  }, [shows, proposal, documents, draft, screens, showScreen]);
}

/** The marks of the chosen changes, while a finished proposal is looked at. */
function useProposalMarks(screens: readonly PlacedScreen[]): ProposalOverlay | undefined {
  const m = useMessages(aiMessages);
  const proposal = useAssistantState((s) => (s.phase === "ready" ? s.proposal : undefined));
  const chosen = useAssistantState((s) => s.chosen);
  const roots = useKept(
    useMemo(() => new Map(screens.flatMap((s) => (s.root === undefined ? [] : [[s.id, s.root.id]]))), [screens]),
  );
  return useMemo(
    () =>
      proposal === undefined
        ? undefined
        : { marks: marksOf(proposal.changes, chosen, (id) => roots.get(id)), text: (mark) => m.marks[mark] },
    [proposal, chosen, roots, m],
  );
}

/** Says that the canvas shows what the draft does not have. */
function PreviewHint(): ReactElement | null {
  const m = useMessages(aiMessages);
  return useShowsChanges() ? (
    <output className="pc-live-hint" data-kind="proposal">
      <Icon name="sparkle" />
      {m.previewing}
    </output>
  ) : null;
}

/** The assistant's commands: its pane, and the pane ready to change the selection. */
function useAssistantCommands(ask: AskAssistant, openPane: () => void): void {
  const m = useMessages(aiMessages);
  const commands = useMemo<readonly Command[]>(
    () => [
      // Without a permission: the pane says why the assistant cannot be used, and what would change that.
      { id: "ai.open", title: m.open, group: "edit", shortcut: "mod+i", permission: null, run: openPane },
      { id: "ai.change", title: m.editWithAi, group: "edit", permission: null, run: () => ask("change") },
      { id: "ai.screens", title: m.screensWithAi, group: "edit", permission: null, run: () => ask("screens") },
      { id: "ai.flow", title: m.flowWithAi, group: "edit", permission: null, run: () => ask("flow") },
      { id: "ai.data", title: m.dataWithAi, group: "edit", permission: null, run: () => ask("data") },
    ],
    [m, ask, openPane],
  );
  useScopedCommands("plugin-ai", commands);
}

/**
 * The assistant on the plugin canvas (AI-005, AI-006): its pane in the inspector, the marks of its changes, the hint
 * that the canvas shows a proposal, the comparison, and the commands that open it.
 */
export function useCanvasAssistant(facts: CanvasFacts): CanvasAssistant {
  const { appId, pluginId, editorSessionId, screens, selected, screenOf, pathOf, look } = facts;
  const [comparing, setComparing] = useState(false);
  const ready = useAssistantState((s) => s.phase === "ready");
  useAssistantCommands(facts.ask, facts.openPane);
  useFollowNewScreen(facts);
  const marks = useProposalMarks(screens);
  const target = useKept(
    useMemo(() => targetOf(selected, screens, screenOf, pathOf), [selected, screens, screenOf, pathOf]),
    same,
  );
  const edited = useContents();
  const { draft } = facts;
  const data = useKept(
    useMemo(() => dataOf(target, draft ?? [], edited), [target, draft, edited]),
    same,
  );
  // A new screen is named by its page rather than by a widget.
  const { nodeAction } = facts;
  const showScreen = useHandler(facts.showScreen);
  const show = useCallback(
    (id: string) => (screens.some((s) => s.id === id) ? () => showScreen(id) : nodeAction(id)),
    [screens, nodeAction, showScreen],
  );
  const compare = useCallback(() => setComparing(true), []);
  const pane = useMemo(
    () => (
      <Suspense fallback={<Spinner />}>
        <AssistantPanel
          appId={appId}
          pluginId={pluginId}
          editorSessionId={editorSessionId}
          target={target}
          data={data}
          nodeAction={show}
          onCompare={compare}
        />
      </Suspense>
    ),
    [appId, pluginId, editorSessionId, target, data, show, compare],
  );
  const over = (
    <>
      <PreviewHint />
      {comparing && ready && (
        <Suspense fallback={null}>
          <Comparison appId={appId} pluginId={pluginId} look={look} onClose={() => setComparing(false)} />
        </Suspense>
      )}
    </>
  );
  return { pane, marks, over };
}
