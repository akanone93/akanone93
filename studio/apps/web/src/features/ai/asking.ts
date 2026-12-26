// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/** What each kind of request asks for, what it is about, and whether it can be sent (AI-010). */

import { type AiProposal, AiTask } from "@plux/api";
import type { AiMessages } from "./ai.messages.ts";
import type { AskMode, AskTarget, Subject } from "./assistant.ts";

/** What a change would be about, from the canvas's selection. */
export interface PromptTarget extends AskTarget {
  /** The title of the screen. */
  readonly screen: string;
  /** The selection reaches over several screens, which one request cannot. */
  readonly spread: boolean;
}

/** What the canvas and the other panes say a request could be about. */
export interface About {
  readonly target: PromptTarget | undefined;
  /** The flow or the document with data sources another pane asked about. */
  readonly subject: Subject | undefined;
  /** The document whose data sources get mock data when no pane said so. */
  readonly data: Subject | undefined;
}

export interface Asking {
  readonly task: AiTask;
  readonly label: string;
  readonly example: string;
  /** The button's text. */
  readonly send: string;
  /** What the request is about, or what is missing for one. */
  readonly about: string | undefined;
  readonly target: AskTarget | undefined;
  /** Whether there is all a request needs, its text aside. */
  readonly ready: boolean;
}

const TASKS: Readonly<Record<AskMode, AiTask>> = {
  create: AiTask.PAGE,
  screens: AiTask.PLUGIN,
  flow: AiTask.GRAPH,
  change: AiTask.EDIT,
  data: AiTask.MOCK,
};

/** The kinds of request in the order they are offered. */
export const MODES: readonly AskMode[] = ["create", "screens", "change", "flow", "data"];

function changeText(target: PromptTarget | undefined, m: AiMessages): string {
  if (target === undefined) {
    return m.targetNone;
  }
  if (target.spread) {
    return m.targetScreens;
  }
  const { nodeIds, screen } = target;
  return nodeIds.length === 0 ? m.targetScreen(screen) : m.targetWidgets(nodeIds.length, screen);
}

const whole = (s: Subject | undefined): AskTarget | undefined => s && { document: s.document, nodeIds: [] };

/** The form of one kind of request. */
export function asking(mode: AskMode, { target, subject, data }: About, m: AiMessages): Asking {
  const task = TASKS[mode];
  const fresh = { task, about: undefined, target: undefined, ready: true };
  switch (mode) {
    case "create":
      return { ...fresh, label: m.describeScreen, example: m.exampleScreen, send: m.create };
    case "screens":
      return {
        ...fresh,
        label: m.describeScreens,
        example: m.exampleScreens,
        send: m.createScreens,
        about: m.targetPlugin,
      };
    case "flow":
      return subject === undefined
        ? { ...fresh, label: m.describeFlow, example: m.exampleFlow, send: m.createFlow }
        : {
            task,
            label: m.describeChange,
            example: m.exampleFlowChange,
            send: m.change,
            about: m.targetFlow(subject.name),
            target: whole(subject),
            ready: true,
          };
    case "data": {
      const of = subject ?? data;
      return {
        task,
        label: m.describeData,
        example: m.exampleData,
        send: m.createData,
        about: of === undefined ? m.targetNoData : m.targetData(of.name),
        target: whole(of),
        ready: of !== undefined,
      };
    }
    case "change":
      return {
        task,
        label: m.describeChange,
        example: m.exampleChange,
        send: m.change,
        about: changeText(target, m),
        target,
        ready: target !== undefined && !target.spread,
      };
  }
}

/** The name of a document without its folders and endings: `pay` for `plugins/shop/actions/pay.graph.json`. */
const stem = (path: string) => path.slice(path.lastIndexOf("/") + 1).replace(/(\.[a-z]+)?\.json$/, "");

/** How to ask again what an earlier request asked: its kind, and the document it was about. */
export function askedBefore(p: AiProposal): { readonly mode: AskMode; readonly subject: Subject | undefined } {
  const mode = MODES.find((k) => TASKS[k] === p.task) ?? "create";
  const about = (mode === "flow" || mode === "data") && p.document !== "";
  return { mode, subject: about ? { document: p.document, name: stem(p.document) } : undefined };
}
