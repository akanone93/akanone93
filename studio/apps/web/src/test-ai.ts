// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { create, type MessageInitShape } from "@bufbuild/protobuf";
import { Code, ConnectError, type createRouterTransport } from "@connectrpc/connect";
import {
  type AiChangeSchema,
  type AiProposal,
  AiProposalSchema,
  AiProposalStatus,
  AiService,
  AiTask,
  type AiTaskAvailabilitySchema,
  type ApplyProposalRequest,
  GetAiUsageResponseSchema,
  LimitUsageSchema,
  type StartProposalRequest,
  type WatchProposalResponseSchema,
} from "@plux/api";

/** The tasks a model does, by the names the fixture uses. */
const TASKS = {
  page: AiTask.PAGE,
  plugin: AiTask.PLUGIN,
  edit: AiTask.EDIT,
  graph: AiTask.GRAPH,
  mock: AiTask.MOCK,
} as const;

/** What a set of changes makes of the draft: each touched document before and after, null for one that is not there. */
export type AiOutcome = Readonly<Record<string, { readonly before: unknown; readonly after: unknown }>>;

/** The AI service in memory. A started request sends `steps`, waits for `gate`, then ends as `result`. */
export interface AiFixture {
  /** Changes to what each task's availability says; all are available without it. */
  tasks?: Partial<Record<keyof typeof TASKS, MessageInitShape<typeof AiTaskAvailabilitySchema>>>;
  /** Requests of this hour and their limit, reported as nearly used up. */
  hour?: readonly [number, number];
  /** The person's requests of before, newest first. */
  proposals?: ProposalInit[];
  steps?: MessageInitShape<typeof WatchProposalResponseSchema>[];
  gate?: Promise<unknown>;
  result?: ProposalInit;
  /** What accepting the given changes gives, by their ids. */
  outcome?: (changes: readonly number[]) => AiOutcome;
  /** Changes that no longer fit the draft, with the reason. */
  conflicts?: { readonly change: number; readonly reason: string }[];
  /** The next call of a method, by its local name, is refused with this text. */
  refuse?: Record<string, string>;
  /** What was used, whatever time is asked for. */
  usage?: MessageInitShape<typeof GetAiUsageResponseSchema>;
  /** What the screens sent, in order. */
  usageAsked?: { readonly from: string; readonly to: string }[];
  started?: StartProposalRequest[];
  refined?: { id: string; prompt: string }[];
  previewed?: (readonly number[])[];
  applied?: ApplyProposalRequest[];
  /** The proposals that were cancelled or rejected. */
  ended?: string[];
}

type Register = Parameters<Parameters<typeof createRouterTransport>[0]>[0]["service"];

const encoder = new TextEncoder();
/** A value as the API sends JSON; nothing for one that is not there. */
export const bytes = (value: unknown): Uint8Array =>
  value === null || value === undefined ? new Uint8Array() : encoder.encode(JSON.stringify(value));

/** A change of a proposal, with JSON values for its sides. */
export function change(
  id: number,
  op: string,
  rest: Omit<MessageInitShape<typeof AiChangeSchema>, "$typeName" | "before" | "after"> & {
    readonly before?: unknown;
    readonly after?: unknown;
  },
): MessageInitShape<typeof AiChangeSchema> {
  return { group: id, ...rest, id, op, before: bytes(rest.before), after: bytes(rest.after) };
}

type ProposalInit = Omit<MessageInitShape<typeof AiProposalSchema>, "$typeName">;

/** A proposal with some fields changed. */
function changed(p: AiProposal, init: ProposalInit): AiProposal {
  const { $typeName: _name, $unknown: _unknown, ...fields } = p;
  return create(AiProposalSchema, { ...fields, ...init });
}

/** Keeps a document accepting a proposal wrote, for the lists read afterwards. */
type Write = (pluginId: string, path: string, json: unknown) => void;

export function aiServices(service: Register, fx: AiFixture, write: Write): void {
  const made = new Map<string, AiProposal>();
  for (const p of fx.proposals ?? []) {
    made.set(p.id ?? "", create(AiProposalSchema, p));
  }
  let count = 0;
  const refuse = (method: string) => {
    const text = fx.refuse?.[method];
    if (text !== undefined) {
      delete fx.refuse?.[method];
      throw new ConnectError(text, Code.FailedPrecondition);
    }
  };
  const got = (id: string): AiProposal => {
    const p = made.get(id);
    if (p === undefined) {
      throw new ConnectError("PLX-9001: no such proposal", Code.NotFound);
    }
    return p;
  };
  const start = (init: ProposalInit): AiProposal => {
    count += 1;
    const id = `proposal-${count}`;
    const p = create(AiProposalSchema, { ...init, id, status: AiProposalStatus.QUEUED });
    made.set(id, p);
    return p;
  };
  const end = (id: string, status: AiProposalStatus): AiProposal => {
    const p = changed(got(id), { status });
    made.set(id, p);
    return p;
  };
  const task = (id: AiTask, over: MessageInitShape<typeof AiTaskAvailabilitySchema> = {}) => ({
    task: id,
    available: true,
    provider: "Example AI",
    model: "example-large",
    ...over,
  });
  service(AiService, {
    getAiAvailability: () => ({
      tasks: (Object.keys(TASKS) as (keyof typeof TASKS)[]).map((name) => task(TASKS[name], fx.tasks?.[name])),
      limits:
        fx.hour === undefined
          ? []
          : [
              create(LimitUsageSchema, {
                key: "ai.requestsPerHourPerUser",
                value: BigInt(fx.hour[0]),
                effective: BigInt(fx.hour[1]),
                warning: true,
              }),
            ],
    }),
    getAiUsage: ({ from, to }) => {
      fx.usageAsked?.push({ from, to });
      return create(GetAiUsageResponseSchema, fx.usage);
    },
    startProposal: (req) => {
      refuse("startProposal");
      fx.started?.push(req);
      const { appId, pluginId, prompt, document, nodeIds } = req;
      return { proposal: start({ appId, pluginId, task: req.task, prompt, document, nodeIds }) };
    },
    refineProposal: (req) => {
      refuse("refineProposal");
      fx.refined?.push({ id: req.id, prompt: req.prompt });
      const was = end(req.id, AiProposalStatus.REPLACED);
      return { proposal: start({ appId: was.appId, pluginId: was.pluginId, task: was.task, prompt: req.prompt }) };
    },
    async *watchProposal(req) {
      got(req.id);
      for (const s of fx.steps ?? []) {
        yield s;
      }
      await fx.gate;
      const p = got(req.id);
      if (p.status === AiProposalStatus.QUEUED || p.status === AiProposalStatus.RUNNING) {
        made.set(p.id, changed(p, { status: AiProposalStatus.READY, ...fx.result, id: p.id }));
      }
      const proposal = got(req.id);
      yield { status: proposal.status, proposal };
    },
    cancelProposal: (req) => {
      refuse("cancelProposal");
      fx.ended?.push(req.id);
      return { proposal: end(req.id, AiProposalStatus.CANCELLED) };
    },
    getProposal: (req) => ({ proposal: got(req.id) }),
    // As the server lists them: newest first and without their changes.
    listProposals: () => ({
      proposals: [...made.values()].reverse().map((p) => changed(p, { changes: [] })),
    }),
    previewProposal: (req) => {
      refuse("previewProposal");
      fx.previewed?.push(req.changes);
      const outcome = Object.entries(fx.outcome?.(req.changes) ?? {});
      return {
        before: outcome.map(([path, d]) => ({ path, content: bytes(d.before) })),
        after: outcome.map(([path, d]) => ({ path, content: bytes(d.after) })),
        conflicts: (fx.conflicts ?? []).filter((c) => req.changes.includes(c.change)),
      };
    },
    applyProposal: (req) => {
      refuse("applyProposal");
      fx.applied?.push(req);
      const p = got(req.id);
      const documents = Object.entries(fx.outcome?.(req.changes) ?? {}).map(([path, d]) => {
        write(p.pluginId, path, d.after);
        return { pluginId: p.pluginId, path, revision: 2n, content: bytes(d.after) };
      });
      const done = changed(p, {
        status: AiProposalStatus.APPLIED,
        changes: p.changes.map((c) => ({ ...c, accepted: req.changes.includes(c.id) })),
      });
      made.set(p.id, done);
      return { proposal: done, drafts: [{ pluginId: p.pluginId, documents }] };
    },
    rejectProposal: (req) => {
      refuse("rejectProposal");
      fx.ended?.push(req.id);
      return { proposal: end(req.id, AiProposalStatus.REJECTED) };
    },
  });
}
