// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { create, type MessageInitShape } from "@bufbuild/protobuf";
import { Code, ConnectError, type ServiceImpl } from "@connectrpc/connect";
import {
  type AiModel,
  AiModelSchema,
  AiModelTest,
  type AiProvider,
  AiProviderSchema,
  type AiProviderService,
  type AiProviderSpec,
  AiProviders,
  type AiTask,
  type AiTaskModel,
  AiTaskModelSchema,
} from "@plux/api";

/** The administration of AI in memory: what an administrator writes is there when it is read again. */
export interface AiAdminFixture {
  /** Whether the installation permits AI; it does without this. */
  enabled?: boolean;
  policy?: AiProviders;
  providers?: MessageInitShape<typeof AiProviderSchema>[];
  tasks?: MessageInitShape<typeof AiTaskModelSchema>[];
  /** What a model's test ends as, once the list was read again; it passes without this. */
  tested?: MessageInitShape<typeof AiModelSchema>;
  /** The next call of a method, by its local name, is refused with this text. */
  refuse?: Record<string, string>;
  /** The changes the pages sent, in order. */
  calls?: { readonly method: string; readonly request: Readonly<Record<string, unknown>> }[];
}

const hintOf = (secret: string) => `…${secret.slice(-4)}`;

/** Refuses the next call of a method once, as a fixture says. */
export function refuseOnce(refuse: Record<string, string> | undefined, method: string): void {
  const text = refuse?.[method];
  if (refuse !== undefined && text !== undefined) {
    delete refuse[method];
    throw new ConnectError(text, Code.FailedPrecondition);
  }
}

export function aiProviderAdmin(fx: AiAdminFixture): Partial<ServiceImpl<typeof AiProviderService>> {
  let providers: AiProvider[] = (fx.providers ?? []).map((p) => create(AiProviderSchema, p));
  let tasks: AiTaskModel[] = (fx.tasks ?? []).map((t) => create(AiTaskModelSchema, t));
  let policy = fx.policy ?? AiProviders.UNSPECIFIED;
  let count = 0;
  const change = (method: string, message: object) => {
    const { $typeName: _name, $unknown: _unknown, ...request } = message as Record<string, unknown>;
    fx.calls?.push({ method, request });
    refuseOnce(fx.refuse, method);
  };
  const specified = (spec: AiProviderSpec | undefined, credentialHint: string) => ({
    name: spec?.name ?? "",
    baseUrl: spec?.baseUrl ?? "",
    enabled: spec?.enabled ?? false,
    offeredToAll: spec?.offeredToAll ?? false,
    offeredTo: spec?.offeredTo ?? [],
    credentialHint: spec?.clearCredential === true ? "" : spec?.credential ? hintOf(spec.credential) : credentialHint,
  });
  const provider = (id: string): AiProvider => {
    const found = providers.find((p) => p.id === id);
    if (found === undefined) {
      throw new ConnectError("PLX-7001: no such AI provider", Code.NotFound);
    }
    return found;
  };
  const holderOf = (modelId: string): [AiProvider, AiModel] => {
    for (const p of providers) {
      const model = p.models.find((m) => m.id === modelId);
      if (model !== undefined) {
        return [p, model];
      }
    }
    throw new ConnectError("PLX-7001: no such AI model", Code.NotFound);
  };
  /** The tests that run have ended when the list is read the next time. */
  const endTests = () => {
    for (const p of providers) {
      for (const m of p.models.filter((one) => one.test === AiModelTest.TESTING)) {
        Object.assign(m, { test: AiModelTest.PASSED, format: "schema", reportsUsage: true, ...fx.tested });
      }
    }
  };
  return {
    listAiProviders: (req) => {
      refuseOnce(fx.refuse, "listAiProviders");
      const seen = providers.filter((p) => !req.installationWide || p.installation);
      const answer = { providers: structuredClone(seen), tasks: structuredClone(tasks) };
      endTests();
      return answer;
    },
    createAiProvider: (req) => {
      change("createAiProvider", req);
      count += 1;
      const made = create(AiProviderSchema, {
        ...specified(req.spec, ""),
        id: `provider-${count}`,
        key: req.key,
        installation: req.installationWide,
      });
      providers = [...providers, made];
      return { provider: made };
    },
    updateAiProvider: (req) => {
      change("updateAiProvider", req);
      const p = provider(req.id);
      Object.assign(p, specified(req.spec, p.credentialHint));
      return { provider: p };
    },
    deleteAiProvider: (req) => {
      change("deleteAiProvider", req);
      const gone = provider(req.id);
      providers = providers.filter((p) => p !== gone);
      tasks = tasks.filter((t) => !gone.models.some((m) => m.id === t.modelId));
      return {};
    },
    createAiModel: (req) => {
      change("createAiModel", req);
      count += 1;
      const made = create(AiModelSchema, {
        id: `model-${count}`,
        providerId: req.providerId,
        model: req.model,
        name: req.name === "" ? req.model : req.name,
        contextTokens: req.contextTokens,
        test: AiModelTest.TESTING,
      });
      provider(req.providerId).models.push(made);
      if (tasks.length === 0) {
        tasks = [create(AiTaskModelSchema, { modelId: made.id, installation: req.installationWide })];
      }
      return { model: made };
    },
    updateAiModel: (req) => {
      change("updateAiModel", req);
      const [, model] = holderOf(req.id);
      Object.assign(model, { name: req.name, contextTokens: req.contextTokens });
      return { model };
    },
    deleteAiModel: (req) => {
      change("deleteAiModel", req);
      const [p, model] = holderOf(req.id);
      p.models = p.models.filter((m) => m !== model);
      tasks = tasks.filter((t) => t.modelId !== model.id);
      return {};
    },
    testAiModel: (req) => {
      change("testAiModel", req);
      const [, model] = holderOf(req.id);
      Object.assign(model, { test: AiModelTest.TESTING, testCode: "", testMessage: "" });
      return { model };
    },
    setAiTaskModel: (req) => {
      change("setAiTaskModel", req);
      const { task, modelId, fallbackModelId, installationWide } = req;
      tasks = tasks.filter((t) => t.task !== (task as AiTask) || t.installation !== installationWide);
      if (modelId !== "") {
        tasks.push(create(AiTaskModelSchema, { task, modelId, fallbackModelId, installation: installationWide }));
      }
      return { tasks };
    },
    getAiPolicy: () => ({ providers: policy, enabled: fx.enabled ?? true }),
    setAiPolicy: (req) => {
      change("setAiPolicy", req);
      policy = req.providers;
      return { providers: policy };
    },
  };
}
