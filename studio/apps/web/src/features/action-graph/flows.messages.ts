// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { I18n } from "@lingui/core";

/** Messages of a plugin's named flows (STU-065, ACT-061, NAV-009): their list, and the dialogs that make and rename one. */
export function flowsMessages(i18n: I18n) {
  return {
    heading: i18n._({
      id: "flows.heading",
      message: "Flows",
      comment: "Heading of the list of a plugin's named flows (reusable action graphs) in the Editors pane.",
    }),
    none: i18n._({
      id: "flows.none",
      message: "No flows yet. A flow is a named graph of steps that callFlow runs, or that guards a page.",
      comment: "Shown when the plugin has no named flow. callFlow is the name of an action; do not translate it.",
    }),
    newFlow: i18n._({
      id: "flows.new",
      message: "New flow",
      comment: "Button, and title of its dialog: makes a new named flow in the plugin.",
    }),
    newOption: i18n._({
      id: "flows.newOption",
      message: "New flow…",
      comment: "Last option of the list of flows a page can use as a guard: opens the dialog that makes one.",
    }),
    open: (name: string) =>
      i18n._({
        id: "flows.open",
        message: "Open flow {name}",
        values: { name },
        comment: "Accessible name of a flow in the list: opens it in the action graph editor.",
      }),
    rename: (name: string) =>
      i18n._({
        id: "flows.rename",
        message: "Rename flow {name}",
        values: { name },
        comment: "Accessible name of the button that renames a flow, and title of its dialog.",
      }),
    remove: (name: string) =>
      i18n._({
        id: "flows.remove",
        message: "Delete flow {name}",
        values: { name },
        comment: "Accessible name of the button that deletes a flow.",
      }),
    guard: i18n._({
      id: "flows.guard",
      message: "Page guard",
      comment: "A flow that decides whether a page opens: a mark in the list, and a choice in the new flow dialog.",
    }),
    steps: i18n._({
      id: "flows.steps",
      message: "Steps other actions run",
      comment: "Choice in the new flow dialog: an ordinary flow, which the callFlow action runs.",
    }),
    name: i18n._({ id: "flows.name", message: "Name", comment: "Label of a flow's name field." }),
    nameHelp: i18n._({
      id: "flows.nameHelp",
      message: "Lower-case letters, digits and hyphens, such as require-sign-in.",
      comment: "Under a flow's name field. The example is a name as typed; do not translate it.",
    }),
    nameForm: i18n._({
      id: "flows.nameForm",
      message: "Use lower-case letters, digits and single hyphens, starting with a letter, 64 characters at most.",
      comment: "Shown when a flow's name has a form that is not allowed.",
    }),
    nameTaken: (name: string) =>
      i18n._({
        id: "flows.nameTaken",
        message: "This plugin already has an action graph named {name}.",
        values: { name },
        comment: "Shown when another action graph of the plugin has the name.",
      }),
    use: i18n._({
      id: "flows.use",
      message: "Use",
      comment: "Label of the choice of what a new flow is for: steps other actions run, or a page guard.",
    }),
    stepsHelp: i18n._({
      id: "flows.stepsHelp",
      message: "It starts without steps. Add them in the editor, then run it from any action with callFlow.",
      comment: "New flow dialog, for an ordinary flow. callFlow is the name of an action; do not translate it.",
    }),
    guardHelp: i18n._({
      id: "flows.guardHelp",
      message:
        "It starts by letting signed-in users in and showing the page's fallback to everyone else. Change its steps in the editor.",
      comment: "New flow dialog, for a page guard: what the steps it starts with do.",
    }),
    create: i18n._({ id: "flows.create", message: "Create", comment: "Button that makes the new flow." }),
    renameHelp: i18n._({
      id: "flows.renameHelp",
      message: "Every step that runs this flow follows the new name.",
      comment: "In the dialog that renames a flow.",
    }),
    renameAction: i18n._({ id: "flows.renameAction", message: "Rename", comment: "Button that renames the flow." }),
    deleteTitle: (name: string) =>
      i18n._({
        id: "flows.deleteTitle",
        message: "Delete flow {name}?",
        values: { name },
        comment: "Title of the question before a flow is deleted.",
      }),
    deleteText: i18n._({
      id: "flows.deleteText",
      message: "Nothing in the app uses it. Deleting it cannot be undone.",
      comment: "Text of the question before a flow is deleted.",
    }),
    deleteAction: i18n._({ id: "flows.deleteAction", message: "Delete", comment: "Button that deletes the flow." }),
    cancel: i18n._({ id: "flows.cancel", message: "Cancel", comment: "Button that closes a flow dialog unchanged." }),
    close: i18n._({
      id: "flows.close",
      message: "Close",
      comment: "Accessible name of a flow dialog's close button.",
    }),
    editorTitle: (name: string) =>
      i18n._({
        id: "flows.editorTitle",
        message: "Flow {name}",
        values: { name },
        comment: "Title of the action graph editor while it edits a named flow instead of a widget's event.",
      }),
  };
}

export type FlowsMessages = ReturnType<typeof flowsMessages>;
