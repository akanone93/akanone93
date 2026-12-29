// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { AiProviderService, AiTask } from "@plux/api";
import { Select, type SelectOption } from "@plux/ui";
import { type ReactElement, useState } from "react";
import { DataTable } from "../../components/page.tsx";
import { useMessages } from "../../lib/steady.ts";
import { type AiAdminMessages, aiAdminMessages } from "./ai-admin.messages.ts";
import { type AiSetup, Refused } from "./ai-parts.tsx";
import { aiTasks, choiceFor, type ModelOption, modelOptions } from "./ai-setup.ts";
import { useRpc, useRun } from "./use-admin.ts";

/** Stands in the lists for "no model"; a select needs a value for every entry. */
const nobody = "none";

export function taskName(task: AiTask, m: AiAdminMessages): string {
  switch (task) {
    case AiTask.PAGE:
      return m.taskNames.page;
    case AiTask.PLUGIN:
      return m.taskNames.plugin;
    case AiTask.EDIT:
      return m.taskNames.edit;
    case AiTask.GRAPH:
      return m.taskNames.graph;
    case AiTask.MOCK:
      return m.taskNames.mock;
    default:
      return m.taskNames.every;
  }
}

/**
 * Which model does which task, and which one takes over while the first cannot be reached. A task without a choice
 * says which model does it instead (AI-001).
 */
export function Tasks({ wide, setup }: { readonly wide: boolean; readonly setup: AiSetup }): ReactElement {
  const m = useMessages(aiAdminMessages);
  const rpc = useRpc(AiProviderService);
  const { run, error } = useRun();
  const models = modelOptions(setup.providers);
  const wordOf = (o: ModelOption) => m.optionOf(o.name, o.provider);
  const nameOf = (id: string) => {
    const found = models.find((o) => o.id === id);
    return found === undefined ? m.notChosen : wordOf(found);
  };
  // Models a request can go to, and the chosen one whatever its state, so that the list says what is chosen.
  const listed = (chosen: string, without: string): SelectOption[] =>
    models
      .filter((o) => o.id !== without && (o.ready || o.id === chosen))
      .map((o) => ({ value: o.id, label: o.ready ? wordOf(o) : m.optionNotReady(wordOf(o)) }));
  // What was just chosen shows at once, until the list was read again or the server refused it.
  const [sent, setSent] = useState<{ readonly task: AiTask; readonly first: string; readonly second: string }>();
  const chosenFor = (task: AiTask) => {
    const { own, otherwise } = choiceFor(setup.tasks, task, wide);
    const stored = { first: own?.modelId ?? "", second: own?.fallbackModelId ?? "" };
    return { ...(sent?.task === task ? sent : stored), otherwise };
  };
  const save = async (task: AiTask, first: string, second: string) => {
    const now = chosenFor(task);
    if (now.first === first && now.second === second) {
      return;
    }
    setSent({ task, first, second });
    await run(() => rpc.setAiTaskModel({ task, modelId: first, fallbackModelId: second, installationWide: wide }));
    setSent(undefined);
  };
  return (
    <section aria-label={m.tasks} className="flex flex-col gap-5">
      <h2>{m.tasks}</h2>
      <Refused error={error} />
      <DataTable
        caption={m.tasks}
        heads={[m.task, m.model, m.takesOver]}
        rows={aiTasks.map((task) => {
          const { first, second, otherwise } = chosenFor(task);
          const name = taskName(task, m);
          return {
            key: String(task),
            cells: [
              name,
              <Select
                key="model"
                label={m.modelFor(name)}
                value={first === "" ? nobody : first}
                options={[
                  {
                    value: nobody,
                    label: otherwise === undefined ? m.notChosen : m.asOtherwise(nameOf(otherwise.modelId)),
                  },
                  ...listed(first, ""),
                ]}
                onValueChange={(id) =>
                  void (id === nobody ? save(task, "", "") : save(task, id, id === second ? "" : second))
                }
              />,
              <Select
                key="second"
                label={m.secondFor(name)}
                disabled={first === ""}
                value={second === "" ? nobody : second}
                options={[{ value: nobody, label: m.noSecond }, ...listed(second, first)]}
                onValueChange={(id) => void save(task, first, id === nobody ? "" : id)}
              />,
            ],
          };
        })}
      />
    </section>
  );
}
