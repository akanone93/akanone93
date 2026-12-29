// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/** What a proposal's changes and refusals say in the person's words (AI-005). */

import { type AiChange, AiProposalStatus, type AiTaskAvailability } from "@plux/api";
import { withReason } from "../../components/refusal.tsx";
import { LockUnavailable } from "../editor/lock-controller.ts";
import type { AiMessages } from "./ai.messages.ts";
import type { Failure } from "./assistant.ts";
import { jsonOf, kindOf, nameOf, readablePath, shortValue } from "./model.ts";

export interface ChangeWords {
  readonly title: string;
  /** The value before and after, for a change of one value. */
  readonly detail: string | undefined;
}

/** The last part of a path, for a document without a name. */
const fileName = (path: string) => path.slice(path.lastIndexOf("/") + 1);

function created(change: AiChange, m: AiMessages): string {
  const content = jsonOf(change.after);
  const name = nameOf(content) ?? fileName(change.file);
  const say = { page: m.say.page, component: m.say.component, actionGraph: m.say.flow }[kindOf(content)];
  return (say ?? m.say.document)(name);
}

/** What a document itself is called in a change, by its file: it has no widget type. */
function wholeOf(file: string, m: AiMessages): string {
  const { whole } = m;
  const endings = [
    [".graph.json", whole.flow],
    [".component.json", whole.component],
    ["plugin.json", whole.plugin],
    ["app.json", whole.app],
  ] as const;
  return endings.find(([ending]) => file.endsWith(ending))?.[1] ?? whole.page;
}

/** One change in a line: what it does, to what, and for a value what it was and is. */
export function describe(change: AiChange, types: ReadonlyMap<string, string>, m: AiMessages): ChangeWords {
  const typeOf = (id: string) => types.get(id) ?? wholeOf(change.file, m);
  const added = jsonOf(change.after);
  const own = typeof added === "object" && added !== null && "type" in added ? String(added["type"]) : undefined;
  const node = own ?? typeOf(change.node === "" ? change.target : change.node);
  const path = readablePath(change.path);
  const has = (v: Uint8Array) => v.length > 0;
  const values = () => {
    const [was, is] = [shortValue(change.before), shortValue(change.after)];
    return m.wasIs(has(change.before) ? was : m.nothing, has(change.after) ? is : m.nothing);
  };
  switch (change.op) {
    case "createDocument":
      return { title: created(change, m), detail: undefined };
    case "insertNode":
      return { title: m.say.insert(node, typeOf(change.target)), detail: undefined };
    case "replaceNode":
      return { title: m.say.replace(typeOf(change.target)), detail: undefined };
    case "moveNode":
      return { title: m.say.move(typeOf(change.node), typeOf(change.target)), detail: undefined };
    case "deleteNode":
      return { title: m.say.remove(typeOf(change.target === "" ? change.node : change.target)), detail: undefined };
    case "setValue":
      return { title: m.say.set(path, typeOf(change.target)), detail: values() };
    case "unsetValue":
      return { title: m.say.unset(path, typeOf(change.target)), detail: values() };
    case "upsertEntry":
      return {
        title: (has(change.before) ? m.say.changeEntry : m.say.addEntry)(change.name, path),
        detail: undefined,
      };
    case "removeEntry":
      return { title: m.say.removeEntry(change.name, path), detail: undefined };
    default:
      return { title: `${change.op} ${path}`.trim(), detail: undefined };
  }
}

/** Why something failed, with the reason: the server's, or that someone else holds a draft's lock. */
export function failureText(failure: Failure, m: AiMessages): string {
  const text = m.failure[failure.doing];
  return failure.error instanceof LockUnavailable ? `${text} ${m.locked}` : withReason(text, failure.error);
}

/** Why a task cannot be used, in the person's language for the reasons that have one, else in the server's words. */
export function unavailableText(task: AiTaskAvailability, m: AiMessages): string {
  switch (task.code) {
    case "PLX-9005":
      return m.unavailableModel;
    case "PLX-9006":
      return m.unavailableOff;
    case "PLX-8030":
      return m.unavailablePermission;
    default:
      return task.reason;
  }
}

/** The state of a request. */
export function statusText(status: AiProposalStatus, m: AiMessages): string {
  switch (status) {
    case AiProposalStatus.QUEUED:
      return m.status.queued;
    case AiProposalStatus.RUNNING:
      return m.status.running;
    case AiProposalStatus.READY:
      return m.status.ready;
    case AiProposalStatus.FAILED:
      return m.status.failed;
    case AiProposalStatus.CANCELLED:
      return m.status.cancelled;
    case AiProposalStatus.APPLIED:
      return m.status.applied;
    case AiProposalStatus.REJECTED:
      return m.status.rejected;
    case AiProposalStatus.REPLACED:
      return m.status.replaced;
    default:
      return m.status.expired;
  }
}
