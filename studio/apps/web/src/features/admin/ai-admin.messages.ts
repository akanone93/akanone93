// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { I18n } from "@lingui/core";

/** Messages of the administration of AI: providers, models, tasks, the policy and the use (AI-001, AI-040, AI-041). */
export function aiAdminMessages(i18n: I18n) {
  return {
    title: i18n._({ id: "aiAdmin.title", message: "AI", comment: "Title of the page that administers AI." }),
    caption: i18n._({
      id: "aiAdmin.caption",
      message: "Which models help the people who build here, and what they used. Devices never ask a model.",
      comment: "Caption of the organisation's AI page.",
    }),
    captionInstallation: i18n._({
      id: "aiAdmin.captionInstallation",
      message: "The models this installation offers its organisations. Each organisation decides whether it uses AI.",
      comment: "Caption of the installation's AI page.",
    }),
    loadFailed: i18n._({
      id: "aiAdmin.loadFailed",
      message: "The providers could not be read.",
      comment: "A failed read on the AI page.",
    }),
    loading: i18n._({ id: "aiAdmin.loading", message: "Loading", comment: "While a part of the AI page is read." }),
    refused: i18n._({
      id: "aiAdmin.refused",
      message: "The change was not saved",
      comment: "Title above the server's reason for refusing a change.",
    }),
    cancel: i18n._({ id: "aiAdmin.cancel", message: "Cancel", comment: "Button that closes a dialog unchanged." }),
    close: i18n._({ id: "aiAdmin.close", message: "Close", comment: "Button that closes a dialog." }),
    save: i18n._({ id: "aiAdmin.save", message: "Save", comment: "Button." }),
    saving: i18n._({ id: "aiAdmin.saving", message: "Saving", comment: "Button while a change is sent." }),

    // What is still missing.
    ready: i18n._({
      id: "aiAdmin.ready",
      message: "AI can be used",
      comment: "Title of a note: everything AI needs is set up.",
    }),
    readyBody: i18n._({
      id: "aiAdmin.readyBody",
      message: "By everyone who has the permission ai.use and may edit the app.",
      comment: "Below “AI can be used”. ai.use is a technical name.",
    }),
    notReady: i18n._({
      id: "aiAdmin.notReady",
      message: "AI cannot be used yet",
      comment: "Title of a note: something is still missing.",
    }),
    missing: {
      installation: i18n._({
        id: "aiAdmin.missingInstallation",
        message: "This installation does not permit AI. Its operator turns it on with the setting ai.enabled.",
        comment: "What is missing. ai.enabled is a technical name.",
      }),
      model: i18n._({
        id: "aiAdmin.missingModel",
        message: "No model is ready. Add a provider and a model; the model is tested when you add it.",
        comment: "What is missing.",
      }),
      policy: i18n._({
        id: "aiAdmin.missingPolicy",
        message: "This organisation does not allow AI. Choose below what it allows.",
        comment: "What is missing.",
      }),
      local: i18n._({
        id: "aiAdmin.missingLocal",
        message: "Only models inside the installation are allowed, and none is ready.",
        comment: "What is missing.",
      }),
      choice: i18n._({
        id: "aiAdmin.missingChoice",
        message: "No model is chosen for any task. Choose one below.",
        comment: "What is missing.",
      }),
    },

    // The policy.
    policy: i18n._({
      id: "aiAdmin.policy",
      message: "What this organisation allows",
      comment: "Heading of the choice whether AI may be used.",
    }),
    policyOff: i18n._({ id: "aiAdmin.policyOff", message: "No AI", comment: "Choice of the policy." }),
    policyOffBody: i18n._({
      id: "aiAdmin.policyOffBody",
      message: "Nobody can ask a model.",
      comment: "Explains the choice “No AI”.",
    }),
    policyLocal: i18n._({
      id: "aiAdmin.policyLocal",
      message: "Models inside the installation",
      comment: "Choice of the policy.",
    }),
    policyLocalBody: i18n._({
      id: "aiAdmin.policyLocalBody",
      message: "Requests and app content stay in the installation.",
      comment: "Explains the choice “Models inside the installation”.",
    }),
    policyAny: i18n._({ id: "aiAdmin.policyAny", message: "Any provider", comment: "Choice of the policy." }),
    policyAnyBody: i18n._({
      id: "aiAdmin.policyAnyBody",
      message:
        "Requests and the parts of the app they need may be sent to the providers below. Secrets and sensitive fields never are.",
      comment: "Explains the choice “Any provider”.",
    }),

    // Providers.
    providers: i18n._({ id: "aiAdmin.providers", message: "Providers", comment: "Heading: the services with models." }),
    providersEmpty: i18n._({
      id: "aiAdmin.providersEmpty",
      message: "No provider yet. Any service with an OpenAI-compatible API works, hosted or your own.",
      comment: "Empty list of providers.",
    }),
    providerAdd: i18n._({ id: "aiAdmin.providerAdd", message: "Add provider", comment: "Button and dialog title." }),
    providerEdit: i18n._({ id: "aiAdmin.providerEdit", message: "Edit provider", comment: "Title of a dialog." }),
    providerMenu: (name: string) =>
      i18n._({
        id: "aiAdmin.providerMenu",
        message: "Actions for {name}",
        comment: "Accessible name of the menu button of a provider or a model.",
        values: { name },
      }),
    edit: i18n._({ id: "aiAdmin.edit", message: "Edit", comment: "Menu entry of a provider or a model." }),
    remove: i18n._({ id: "aiAdmin.remove", message: "Remove", comment: "Menu entry and button." }),
    providerRemoveTitle: (name: string) =>
      i18n._({
        id: "aiAdmin.providerRemoveTitle",
        message: "Remove {name}?",
        comment: "Title of the question before a provider or a model is removed.",
        values: { name },
      }),
    providerRemoveBody: i18n._({
      id: "aiAdmin.providerRemoveBody",
      message:
        "Its models and its stored key are removed with it. Tasks that use them have no model until you choose one.",
      comment: "Body of the question before a provider is removed.",
    }),
    modelRemoveBody: i18n._({
      id: "aiAdmin.modelRemoveBody",
      message: "Tasks that use it have no model until you choose one.",
      comment: "Body of the question before a model is removed.",
    }),
    ofInstallation: i18n._({
      id: "aiAdmin.ofInstallation",
      message: "From the installation",
      comment: "Badge: the installation offers this provider; the organisation cannot change it.",
    }),
    local: i18n._({
      id: "aiAdmin.local",
      message: "Inside the installation",
      comment: "Badge: the model server runs inside the installation, no data leaves it.",
    }),
    external: i18n._({
      id: "aiAdmin.external",
      message: "Outside the installation",
      comment: "Badge: requests are sent to a service outside the installation.",
    }),
    off: i18n._({ id: "aiAdmin.off", message: "Switched off", comment: "Badge of a provider that is not used." }),
    keyStored: (hint: string) =>
      i18n._({
        id: "aiAdmin.keyStored",
        message: "Key {hint}",
        comment: "The stored key of a provider, of which only the last characters are known.",
        values: { hint },
      }),
    keyNone: i18n._({ id: "aiAdmin.keyNone", message: "No key", comment: "A provider without a stored key." }),
    offeredAll: i18n._({
      id: "aiAdmin.offeredAll",
      message: "Offered to every organisation",
      comment: "Which organisations may use a provider.",
    }),
    offeredSome: (count: number) =>
      i18n._({
        id: "aiAdmin.offeredSome",
        message:
          "{count, plural, =0 {Offered to no organisation} one {Offered to one organisation} other {Offered to # organisations}}",
        comment: "Which organisations may use a provider.",
        values: { count },
      }),

    // The form of a provider.
    name: i18n._({ id: "aiAdmin.name", message: "Name", comment: "Field." }),
    nameMissing: i18n._({ id: "aiAdmin.nameMissing", message: "Give it a name.", comment: "Error at the name." }),
    key: i18n._({ id: "aiAdmin.key", message: "Short name", comment: "Field: the key the CLI uses for a provider." }),
    keyHint: i18n._({
      id: "aiAdmin.keyHint",
      message: "Lower-case letters, digits and hyphens. The CLI uses it, and it cannot be changed later.",
      comment: "Hint at the short name.",
    }),
    url: i18n._({ id: "aiAdmin.url", message: "Address of the API", comment: "Field." }),
    urlHint: i18n._({
      id: "aiAdmin.urlHint",
      message: "Most providers end it with /v1.",
      comment: "Hint at the address of the API.",
    }),
    urlInvalid: i18n._({
      id: "aiAdmin.urlInvalid",
      message: "Give an address that starts with https:// or http://.",
      comment: "Error at the address of the API.",
    }),
    credential: i18n._({ id: "aiAdmin.credential", message: "API key", comment: "Field: the provider's secret." }),
    credentialHint: i18n._({
      id: "aiAdmin.credentialHint",
      message: "Stored encrypted and never shown again. Leave it empty for a server that asks for none.",
      comment: "Hint at the API key of a new provider.",
    }),
    credentialKeep: (hint: string) =>
      i18n._({
        id: "aiAdmin.credentialKeep",
        message: "Leave it empty to keep the stored key {hint}.",
        comment: "Hint at the API key when a provider is edited.",
        values: { hint },
      }),
    credentialMoved: i18n._({
      id: "aiAdmin.credentialMoved",
      message: "The address names another host. Give the key again, so that the stored one is not sent to a stranger.",
      comment: "Error at the API key when the address was changed.",
    }),
    credentialClear: i18n._({
      id: "aiAdmin.credentialClear",
      message: "Remove the stored key",
      comment: "Checkbox when a provider is edited.",
    }),
    enabled: i18n._({ id: "aiAdmin.enabled", message: "In use", comment: "Switch: whether the provider is used." }),
    offeredTo: i18n._({
      id: "aiAdmin.offeredTo",
      message: "Who may use it",
      comment: "Heading of the choice which organisations may use a provider.",
    }),
    everyOrganisation: i18n._({
      id: "aiAdmin.everyOrganisation",
      message: "Every organisation",
      comment: "Checkbox.",
    }),

    // Models.
    modelsEmpty: i18n._({
      id: "aiAdmin.modelsEmpty",
      message: "No model yet.",
      comment: "A provider without a model.",
    }),
    modelsOf: (name: string) =>
      i18n._({
        id: "aiAdmin.modelsOf",
        message: "Models of {name}",
        comment: "Accessible name of the list of a provider's models.",
        values: { name },
      }),
    modelAdd: i18n._({ id: "aiAdmin.modelAdd", message: "Add model", comment: "Button and dialog title." }),
    modelAddTo: (name: string) =>
      i18n._({
        id: "aiAdmin.modelAddTo",
        message: "Add model to {name}",
        comment: "Accessible name of the button that adds a model to a provider.",
        values: { name },
      }),
    modelEdit: i18n._({ id: "aiAdmin.modelEdit", message: "Edit model", comment: "Title of a dialog." }),
    model: i18n._({ id: "aiAdmin.model", message: "Model", comment: "Field and column: the provider's model." }),
    modelHint: i18n._({
      id: "aiAdmin.modelHint",
      message: "As the provider names it. It is tested as soon as you add it.",
      comment: "Hint at the model's name.",
    }),
    modelMissing: i18n._({
      id: "aiAdmin.modelMissing",
      message: "Give the provider's name of the model, without spaces.",
      comment: "Error at the model's name.",
    }),
    modelName: i18n._({
      id: "aiAdmin.modelName",
      message: "Name shown to people",
      comment: "Field: how the model is called in Studio.",
    }),
    modelNameHint: i18n._({
      id: "aiAdmin.modelNameHint",
      message: "Leave it empty to show the provider's name.",
      comment: "Hint at the name shown to people.",
    }),
    context: i18n._({
      id: "aiAdmin.context",
      message: "Context window in tokens",
      comment: "Field: how much text the model reads at once.",
    }),
    contextHint: i18n._({
      id: "aiAdmin.contextHint",
      message: "Leave it empty rather than guess.",
      comment: "Hint at the context window.",
    }),
    contextInvalid: i18n._({
      id: "aiAdmin.contextInvalid",
      message: "Give a whole number, such as 32000.",
      comment: "Error at the context window.",
    }),
    contextOf: (tokens: string) =>
      i18n._({
        id: "aiAdmin.contextOf",
        message: "{tokens} tokens of context",
        comment: "The size of a model's context window.",
        values: { tokens },
      }),
    contextUnknown: i18n._({
      id: "aiAdmin.contextUnknown",
      message: "Context window unknown",
      comment: "A model whose context window nobody named.",
    }),
    test: i18n._({ id: "aiAdmin.test", message: "Test again", comment: "Menu entry of a model." }),
    testing: i18n._({ id: "aiAdmin.testing", message: "Being tested", comment: "State of a model." }),
    untested: i18n._({ id: "aiAdmin.untested", message: "Not tested", comment: "State of a model." }),
    passed: i18n._({ id: "aiAdmin.passed", message: "Ready", comment: "State of a model: its test passed." }),
    failed: i18n._({ id: "aiAdmin.failed", message: "Test failed", comment: "State of a model." }),
    testedAt: (time: string) =>
      i18n._({
        id: "aiAdmin.testedAt",
        message: "Tested {time}",
        comment: "When a model was last tested.",
        values: { time },
      }),
    abilities: {
      strict: i18n._({
        id: "aiAdmin.formatStrict",
        message: "Keeps to a JSON Schema",
        comment: "Ability of a model, the best of four.",
      }),
      schema: i18n._({
        id: "aiAdmin.formatSchema",
        message: "Follows a JSON Schema",
        comment: "Ability of a model, the second of four.",
      }),
      json: i18n._({ id: "aiAdmin.formatJson", message: "Answers in JSON", comment: "Ability, the third of four." }),
      text: i18n._({
        id: "aiAdmin.formatText",
        message: "Answers in plain text",
        comment: "Ability of a model, the weakest of four: it needs more repairs.",
      }),
      images: i18n._({ id: "aiAdmin.images", message: "Reads images", comment: "Ability of a model." }),
      estimated: i18n._({
        id: "aiAdmin.estimated",
        message: "Reports no tokens, so its use is estimated",
        comment: "A model that does not say how many tokens it used.",
      }),
    },

    // Tasks.
    tasks: i18n._({ id: "aiAdmin.tasks", message: "Which model does what", comment: "Heading." }),
    task: i18n._({ id: "aiAdmin.task", message: "Task", comment: "Column." }),
    takesOver: i18n._({
      id: "aiAdmin.takesOver",
      message: "Takes over when it cannot be reached",
      comment: "Column: the second model of a task.",
    }),
    taskNames: {
      every: i18n._({ id: "aiAdmin.taskEvery", message: "Everything else", comment: "Every task without a choice." }),
      page: i18n._({ id: "aiAdmin.taskPage", message: "New screens", comment: "A task of AI." }),
      plugin: i18n._({
        id: "aiAdmin.taskPlugin",
        message: "Several screens at once",
        comment: "A task of AI: the screens of a plugin with the way from one to the next.",
      }),
      edit: i18n._({ id: "aiAdmin.taskEdit", message: "Changes to screens", comment: "A task of AI." }),
      graph: i18n._({ id: "aiAdmin.taskGraph", message: "Action flows", comment: "A task of AI." }),
      mock: i18n._({ id: "aiAdmin.taskMock", message: "Mock data", comment: "A task of AI." }),
    },
    modelFor: (task: string) =>
      i18n._({
        id: "aiAdmin.modelFor",
        message: "Model for: {task}",
        comment: "Accessible name of the choice of a task's model.",
        values: { task },
      }),
    secondFor: (task: string) =>
      i18n._({
        id: "aiAdmin.secondFor",
        message: "Takes over for: {task}",
        comment: "Accessible name of the choice of a task's second model.",
        values: { task },
      }),
    asOtherwise: (model: string) =>
      i18n._({
        id: "aiAdmin.asOtherwise",
        message: "No choice of its own: {model}",
        comment: "Choice: the task uses the model that holds without a choice.",
        values: { model },
      }),
    notChosen: i18n._({ id: "aiAdmin.notChosen", message: "Not chosen", comment: "Choice: no model does the task." }),
    noSecond: i18n._({ id: "aiAdmin.noSecond", message: "None", comment: "Choice: no second model." }),
    optionOf: (model: string, provider: string) =>
      i18n._({
        id: "aiAdmin.optionOf",
        message: "{model} at {provider}",
        comment: "A model in a list to choose from.",
        values: { model, provider },
      }),
    optionNotReady: (option: string) =>
      i18n._({
        id: "aiAdmin.optionNotReady",
        message: "{option} (not ready)",
        comment: "A chosen model that cannot be used now.",
        values: { option },
      }),

    // Use.
    usage: i18n._({ id: "aiAdmin.usage", message: "Use", comment: "Heading: how much AI was used." }),
    period: i18n._({ id: "aiAdmin.period", message: "Period", comment: "Choice of the time a report covers." }),
    periods: {
      month: i18n._({ id: "aiAdmin.periodMonth", message: "This month", comment: "Choice of the period." }),
      last: i18n._({ id: "aiAdmin.periodLast", message: "Last month", comment: "Choice of the period." }),
      quarter: i18n._({ id: "aiAdmin.periodQuarter", message: "90 days", comment: "Choice of the period." }),
    },
    group: i18n._({ id: "aiAdmin.group", message: "Per", comment: "Choice how a report adds up: per person, model…" }),
    groups: {
      person: i18n._({ id: "aiAdmin.groupPerson", message: "Person", comment: "Choice and column: per person." }),
      model: i18n._({ id: "aiAdmin.groupModel", message: "Model", comment: "Choice and column: per model." }),
      task: i18n._({ id: "aiAdmin.groupTask", message: "Task", comment: "Choice and column: per task." }),
    },
    usageFailed: i18n._({
      id: "aiAdmin.usageFailed",
      message: "The use could not be read.",
      comment: "A failed read on the AI page.",
    }),
    usageEmpty: i18n._({
      id: "aiAdmin.usageEmpty",
      message: "Nobody used AI in this time.",
      comment: "Empty report.",
    }),
    requests: i18n._({ id: "aiAdmin.requests", message: "Requests", comment: "Column: what people asked for." }),
    calls: i18n._({
      id: "aiAdmin.calls",
      message: "Calls",
      comment: "Column: how often the model was called; one request can take several.",
    }),
    tokensIn: i18n._({ id: "aiAdmin.tokensIn", message: "Tokens sent", comment: "Column." }),
    tokensOut: i18n._({ id: "aiAdmin.tokensOut", message: "Tokens received", comment: "Column." }),
    total: i18n._({ id: "aiAdmin.total", message: "Total", comment: "Last line of a report." }),
    further: i18n._({ id: "aiAdmin.further", message: "Further use", comment: "The uses too small to be listed." }),
    unknownPerson: i18n._({
      id: "aiAdmin.unknownPerson",
      message: "Someone who left",
      comment: "A person whose name is no longer known.",
    }),
    monthLimit: i18n._({
      id: "aiAdmin.monthLimit",
      message: "Tokens of this organisation this month",
      comment: "Label of the meter of the monthly limit.",
    }),
    usedOf: (used: string, limit: string) =>
      i18n._({
        id: "aiAdmin.usedOf",
        message: "{used} of {limit}",
        comment: "What is used of a limit.",
        values: { used, limit },
      }),
  } as const;
}

export type AiAdminMessages = ReturnType<typeof aiAdminMessages>;
