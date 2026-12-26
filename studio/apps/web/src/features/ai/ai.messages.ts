// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { I18n } from "@lingui/core";

/** Messages of the assistant on the plugin canvas (AI-005, AI-006). */
export function aiMessages(i18n: I18n) {
  return {
    tab: i18n._({ id: "ai.tab", message: "AI", comment: "Label of the inspector's pane with the AI assistant." }),
    open: i18n._({
      id: "ai.open",
      message: "AI assistant",
      comment: "Button in the canvas's action bar, and command, that open the AI assistant.",
    }),
    editWithAi: i18n._({
      id: "ai.editWithAi",
      message: "Edit with AI",
      comment: "Context menu entry of a widget or a screen: opens the assistant to change it.",
    }),
    mode: i18n._({
      id: "ai.mode",
      message: "What to do",
      comment: "Accessible name of the choice between the kinds of request, such as a new screen or a change.",
    }),
    modes: {
      create: i18n._({
        id: "ai.modeCreate",
        message: "New screen",
        comment: "Choice: the assistant makes a new screen.",
      }),
      screens: i18n._({
        id: "ai.modeScreens",
        message: "Several screens",
        comment: "Choice: the assistant makes screens that lead to each other.",
      }),
      change: i18n._({
        id: "ai.modeChange",
        message: "Change",
        comment: "Choice: the assistant changes the open screen or the selected widgets.",
      }),
      flow: i18n._({
        id: "ai.modeFlow",
        message: "Flow",
        comment: "Choice: the assistant makes or changes a flow, a named graph of actions.",
      }),
      data: i18n._({
        id: "ai.modeData",
        message: "Mock data",
        comment: "Choice: the assistant fills the mocks of the data sources.",
      }),
    },
    describeScreen: i18n._({
      id: "ai.describeScreen",
      message: "Describe the screen",
      comment: "Label of the prompt field for a new screen.",
    }),
    describeChange: i18n._({
      id: "ai.describeChange",
      message: "Describe the change",
      comment: "Label of the prompt field for a change.",
    }),
    exampleScreen: i18n._({
      id: "ai.exampleScreen",
      message: "A sign-in screen with email, password and a link to reset it",
      comment: "Example in the empty prompt field for a new screen.",
    }),
    exampleChange: i18n._({
      id: "ai.exampleChange",
      message: "Turn this into a list of cards with pictures",
      comment: "Example in the empty prompt field for a change.",
    }),
    describeScreens: i18n._({
      id: "ai.describeScreens",
      message: "Describe the screens",
      comment: "Label of the prompt field for several screens at once.",
    }),
    exampleScreens: i18n._({
      id: "ai.exampleScreens",
      message: "A list of products, a screen for one of them, and a basket",
      comment: "Example in the empty prompt field for several screens.",
    }),
    targetPlugin: i18n._({
      id: "ai.targetPlugin",
      message: "Makes the screens and the way from one to the next. A first screen that is still empty is filled.",
      comment: "Under the prompt field for several screens: what the request does.",
    }),
    createScreens: i18n._({
      id: "ai.createScreens",
      message: "Create screens",
      comment: "Button that sends the request for several screens.",
    }),
    describeFlow: i18n._({
      id: "ai.describeFlow",
      message: "Describe what the flow does",
      comment: "Label of the prompt field for a new flow.",
    }),
    exampleFlow: i18n._({
      id: "ai.exampleFlow",
      message: "Send the order, then show a message. If it fails, offer to try again.",
      comment: "Example in the empty prompt field for a new flow.",
    }),
    exampleFlowChange: i18n._({
      id: "ai.exampleFlowChange",
      message: "Ask for a confirmation before the order is sent",
      comment: "Example in the empty prompt field for a change of a flow.",
    }),
    createFlow: i18n._({
      id: "ai.createFlow",
      message: "Create flow",
      comment: "Button that sends the request for a new flow.",
    }),
    targetFlow: (name: string) =>
      i18n._({
        id: "ai.targetFlow",
        message: "Changes the flow {name}.",
        comment: "Under the prompt field: what the request is about.",
        values: { name },
      }),
    newFlowInstead: i18n._({
      id: "ai.newFlowInstead",
      message: "Ask for a new flow instead",
      comment: "Button under a request that would change an existing flow.",
    }),
    flowWithAi: i18n._({
      id: "ai.flowWithAi",
      message: "New flow with AI",
      comment: "Button over the list of flows, and command: opens the assistant to make one.",
    }),
    editFlowWithAi: (name: string) =>
      i18n._({
        id: "ai.editFlowWithAi",
        message: "Change flow {name} with AI",
        comment: "Accessible name of a button at a flow: opens the assistant to change it.",
        values: { name },
      }),
    describeData: i18n._({
      id: "ai.describeData",
      message: "Describe the data",
      comment: "Label of the prompt field for mock data.",
    }),
    exampleData: i18n._({
      id: "ai.exampleData",
      message: "Eight products of a tea shop, one of them sold out",
      comment: "Example in the empty prompt field for mock data.",
    }),
    createData: i18n._({
      id: "ai.createData",
      message: "Create mock data",
      comment: "Button that sends the request for mock data.",
    }),
    targetData: (name: string) =>
      i18n._({
        id: "ai.targetData",
        message: "Fills the mocks of the data sources of {name}. The canvas shows them.",
        comment: "Under the prompt field: what the request is about; the name is a screen's or a plugin's.",
        values: { name },
      }),
    targetNoData: i18n._({
      id: "ai.targetNoData",
      message: "There is no data source to fill. Add one in the data source designer first.",
      comment: "Under the prompt field for mock data when neither the screen nor the plugin has a data source.",
    }),
    dataWithAi: i18n._({
      id: "ai.dataWithAi",
      message: "Mock data with AI",
      comment: "Button under the list of data sources, and command: opens the assistant to fill their mocks.",
    }),
    screensWithAi: i18n._({
      id: "ai.screensWithAi",
      message: "Several screens with AI",
      comment: "Command: opens the assistant to make screens that lead to each other.",
    }),
    targetScreen: (screen: string) =>
      i18n._({
        id: "ai.targetScreen",
        message: "Changes the screen {screen}. Select widgets to change only those.",
        comment: "Under the prompt field: what the request is about.",
        values: { screen },
      }),
    targetWidgets: (count: number, screen: string) =>
      i18n._({
        id: "ai.targetWidgets",
        message:
          "{count, plural, one {Changes the selected widget} other {Changes the # selected widgets}} on {screen}.",
        comment: "Under the prompt field: what the request is about.",
        values: { count, screen },
      }),
    targetNone: i18n._({
      id: "ai.targetNone",
      message: "Select a screen or widgets to change.",
      comment: "Under the prompt field when nothing is there to change.",
    }),
    targetScreens: i18n._({
      id: "ai.targetScreens",
      message: "The selection is on several screens. Select widgets of one screen.",
      comment: "Under the prompt field when the selection cannot be changed in one request.",
    }),
    create: i18n._({
      id: "ai.create",
      message: "Create screen",
      comment: "Button that sends the request for a new screen.",
    }),
    change: i18n._({
      id: "ai.change",
      message: "Propose change",
      comment: "Button that sends the request for a change.",
    }),
    answeredBy: (model: string, provider: string) =>
      i18n._({
        id: "ai.answeredBy",
        message: "{model} at {provider} answers. The request and the parts of the app it needs are sent there.",
        comment: "Under the prompt field: which model outside the installation gets the request.",
        values: { model, provider },
      }),
    answeredHere: (model: string) =>
      i18n._({
        id: "ai.answeredHere",
        message: "{model} answers, inside this installation.",
        comment: "Under the prompt field: which model of the installation itself gets the request.",
        values: { model },
      }),
    quota: (used: number, limit: number) =>
      i18n._({
        id: "ai.quota",
        message: "Requests used this hour: {used} of {limit}.",
        comment: "Under the prompt field, once most of the person's requests of the hour are used.",
        values: { used, limit },
      }),
    unavailable: i18n._({
      id: "ai.unavailable",
      message: "AI is not available here",
      comment: "Title of the note that says why the person cannot use the assistant.",
    }),
    unavailableOff: i18n._({
      id: "ai.unavailableOff",
      message: "This organisation does not use AI. An administrator can allow it under Administration, AI.",
      comment: "Why the assistant cannot be used.",
    }),
    unavailableModel: i18n._({
      id: "ai.unavailableModel",
      message: "No model does this yet. An administrator can choose one under Administration, AI.",
      comment: "Why the assistant cannot be used.",
    }),
    unavailablePermission: i18n._({
      id: "ai.unavailablePermission",
      message: "Your role does not include AI on this app. An administrator can add the permission ai.use.",
      comment: "Why the assistant cannot be used; ai.use is the permission's name and stays as it is.",
    }),
    availabilityFailed: i18n._({
      id: "ai.availabilityFailed",
      message: "It could not be checked whether AI is available.",
      comment: "Error in the assistant's pane.",
    }),
    earlier: i18n._({
      id: "ai.earlier",
      message: "Earlier requests",
      comment: "Heading of the list of the person's requests for this plugin.",
    }),
    earlierFailed: i18n._({
      id: "ai.earlierFailed",
      message: "The earlier requests could not be read.",
      comment: "Error in place of the list of requests.",
    }),
    openRequest: (prompt: string) =>
      i18n._({
        id: "ai.openRequest",
        message: "Open the request: {prompt}",
        comment: "Accessible name of an earlier request that still runs or waits for a decision.",
        values: { prompt },
      }),
    reuseRequest: (prompt: string) =>
      i18n._({
        id: "ai.reuseRequest",
        message: "Write this request again: {prompt}",
        comment:
          "Accessible name of an earlier request that has ended; choosing it copies its text to the prompt field.",
        values: { prompt },
      }),
    status: {
      queued: i18n._({ id: "ai.statusQueued", message: "Waiting", comment: "State of a request: waits for its turn." }),
      running: i18n._({ id: "ai.statusRunning", message: "Running", comment: "State of a request." }),
      ready: i18n._({
        id: "ai.statusReady",
        message: "Waits for your decision",
        comment: "State of a request: its changes can be accepted or rejected.",
      }),
      failed: i18n._({ id: "ai.statusFailed", message: "Failed", comment: "State of a request." }),
      cancelled: i18n._({ id: "ai.statusCancelled", message: "Stopped", comment: "State of a request." }),
      applied: i18n._({ id: "ai.statusApplied", message: "Accepted", comment: "State of a request." }),
      rejected: i18n._({ id: "ai.statusRejected", message: "Rejected", comment: "State of a request." }),
      replaced: i18n._({
        id: "ai.statusReplaced",
        message: "Replaced",
        comment: "State of a request: a later one that refines it took its place.",
      }),
      expired: i18n._({ id: "ai.statusExpired", message: "Expired", comment: "State of a request: its time is up." }),
    },
    request: i18n._({
      id: "ai.request",
      message: "Your request",
      comment: "Accessible name of the text the person asked for.",
    }),
    queued: i18n._({ id: "ai.queued", message: "Waiting for its turn", comment: "Progress of a request." }),
    thinking: i18n._({
      id: "ai.thinking",
      message: "Thinking",
      comment: "Progress of a request: the model has not answered yet.",
    }),
    reading: (count: number) =>
      i18n._({
        id: "ai.reading",
        message: "{count, plural, one {Asking for one item} other {Asking for # items}}",
        comment: "Progress of a request: the model asks for the details of widgets, actions or parts of the app.",
        values: { count },
      }),
    writing: (count: number) =>
      i18n._({
        id: "ai.writing",
        message: "{count, plural, =0 {Writing} one {Writing, one change so far} other {Writing, # changes so far}}",
        comment: "Progress of a request: the changes arrive.",
        values: { count },
      }),
    checking: i18n._({
      id: "ai.checking",
      message: "Checking the result",
      comment: "Progress of a request: the compiler checks the answer.",
    }),
    repairing: (attempt: number, count: number) =>
      i18n._({
        id: "ai.repairing",
        message: "{count, plural, one {Repairing one problem} other {Repairing # problems}}, attempt {attempt}",
        comment: "Progress of a request: the model corrects its answer.",
        values: { attempt, count },
      }),
    lost: i18n._({
      id: "ai.lost",
      message: "The connection was lost. The request goes on, and Studio connects again.",
      comment: "Progress of a request while Studio is offline.",
    }),
    stop: i18n._({ id: "ai.stop", message: "Stop", comment: "Button that stops a running request." }),
    shown: i18n._({
      id: "ai.shown",
      message: "On the canvas",
      comment: "Label of the switch between the draft and the draft with the proposed changes.",
    }),
    before: i18n._({ id: "ai.before", message: "Before", comment: "The draft without the proposed changes." }),
    after: i18n._({ id: "ai.after", message: "After", comment: "The draft with the proposed changes." }),
    compare: i18n._({
      id: "ai.compare",
      message: "Side by side",
      comment: "Button that opens the comparison of before and after.",
    }),
    previewing: i18n._({
      id: "ai.previewing",
      message: "AI preview. Nothing is in the draft yet.",
      comment: "Hint over the canvas while it shows proposed changes.",
    }),
    decideFirst: i18n._({
      id: "ai.decideFirst",
      message: "The canvas shows the AI's changes. Accept or reject them first, or look at Before.",
      comment: "Why a screen cannot be made, copied, moved or deleted now; Before is the name of a switch.",
    }),
    changes: (count: number) =>
      i18n._({
        id: "ai.changes",
        message: "{count, plural, =0 {No changes} one {One change} other {# changes}}",
        comment: "Heading over the list of proposed changes.",
        values: { count },
      }),
    nothingChanged: i18n._({
      id: "ai.nothingChanged",
      message: "The proposal changes nothing. Describe the request in other words.",
      comment: "In place of an empty list of changes.",
    }),
    decide: i18n._({
      id: "ai.decide",
      message: "Needs your decision",
      comment: "Badge of a change that is relevant for security: it is accepted only when the person chooses it.",
    }),
    acceptAll: (count: number) =>
      i18n._({
        id: "ai.acceptAll",
        message: "{count, plural, one {Accept the change} other {Accept all # changes}}",
        comment: "Button that writes every proposed change to the draft.",
        values: { count },
      }),
    acceptSome: (chosen: number, count: number) =>
      i18n._({
        id: "ai.acceptSome",
        message: "Accept {chosen} of {count} changes",
        comment: "Button that writes the chosen changes to the draft.",
        values: { chosen, count },
      }),
    reject: i18n._({
      id: "ai.reject",
      message: "Reject",
      comment: "Button that closes the proposal without changing anything.",
    }),
    conflicts: (count: number) =>
      i18n._({
        id: "ai.conflicts",
        message:
          "{count, plural, one {One chosen change no longer fits the draft and is left out.} other {# chosen changes no longer fit the draft and are left out.}}",
        comment: "Note over the list of changes: the draft was edited after the request.",
        values: { count },
      }),
    conflict: (reason: string) =>
      i18n._({
        id: "ai.conflict",
        message: "No longer fits: {reason}",
        comment: "Under a change that cannot be applied; the reason comes from the server.",
        values: { reason },
      }),
    refine: i18n._({
      id: "ai.refine",
      message: "Ask for something else",
      comment: "Label of the field that asks for a change of the proposal.",
    }),
    refineExample: i18n._({
      id: "ai.refineExample",
      message: "Make the header smaller",
      comment: "Example in the empty field that asks for a change of the proposal.",
    }),
    send: i18n._({ id: "ai.send", message: "Send", comment: "Button that asks for a change of the proposal." }),
    hints: i18n._({
      id: "ai.hints",
      message: "Hints of the check",
      comment: "Heading of the warnings about the proposal, which do not stop it.",
    }),
    accepted: (count: number) =>
      i18n._({
        id: "ai.accepted",
        message:
          "{count, plural, one {One change is in the draft. Undo takes it back.} other {# changes are in the draft. Undo takes them back as one step.}}",
        comment: "Notice after the proposal was accepted.",
        values: { count },
      }),
    acceptedElsewhere: (count: number) =>
      i18n._({
        id: "ai.acceptedElsewhere",
        message:
          "{count, plural, one {One change is in the draft of another plugin. That plugin's history takes it back.} other {# changes are in the drafts, some in another plugin. The history of each plugin takes them back.}}",
        comment: "Notice after a proposal was accepted that also changed a plugin that is not open.",
        values: { count },
      }),
    leftOut: (count: number) =>
      i18n._({
        id: "ai.leftOut",
        message:
          "{count, plural, one {One change no longer fitted and was left out.} other {# changes no longer fitted and were left out.}}",
        comment: "Notice after the proposal was accepted in part.",
        values: { count },
      }),
    failed: i18n._({
      id: "ai.failed",
      message: "There is no proposal",
      comment: "Title of the note that says why a request ended without a proposal.",
    }),
    again: i18n._({
      id: "ai.again",
      message: "Edit the request",
      comment: "Button after a request failed: puts its text back into the prompt field.",
    }),
    problemsLeft: i18n._({
      id: "ai.problemsLeft",
      message: "What was still wrong",
      comment: "Heading of the findings the model could not repair.",
    }),
    locked: i18n._({
      id: "ai.locked",
      message: "Someone else is editing a draft it changes. Try again when they are done.",
      comment: "Why the changes were not accepted, after that sentence.",
    }),
    failure: {
      start: i18n._({
        id: "ai.failureStart",
        message: "The request was not taken.",
        comment: "Error; the reason follows.",
      }),
      watch: i18n._({
        id: "ai.failureWatch",
        message: "The request could not be opened.",
        comment: "Error; the reason follows.",
      }),
      stop: i18n._({
        id: "ai.failureStop",
        message: "The request was not stopped.",
        comment: "Error; the reason follows.",
      }),
      preview: i18n._({
        id: "ai.failurePreview",
        message: "The canvas could not be brought up to date with the chosen changes.",
        comment: "Error; the reason follows.",
      }),
      accept: i18n._({
        id: "ai.failureAccept",
        message: "The changes were not accepted, and the draft is as it was.",
        comment: "Error; the reason follows.",
      }),
      reject: i18n._({
        id: "ai.failureReject",
        message: "The proposal was not rejected.",
        comment: "Error; the reason follows.",
      }),
    },
    say: {
      page: (name: string) =>
        i18n._({ id: "ai.changePage", message: "New screen {name}", comment: "A proposed change.", values: { name } }),
      component: (name: string) =>
        i18n._({
          id: "ai.changeComponent",
          message: "New component {name}",
          comment: "A proposed change.",
          values: { name },
        }),
      flow: (name: string) =>
        i18n._({
          id: "ai.changeFlow",
          message: "New action flow {name}",
          comment: "A proposed change: a named sequence of actions.",
          values: { name },
        }),
      document: (name: string) =>
        i18n._({
          id: "ai.changeDocument",
          message: "New document {name}",
          comment: "A proposed change.",
          values: { name },
        }),
      insert: (type: string, parent: string) =>
        i18n._({
          id: "ai.changeInsert",
          message: "Add {type} to {parent}",
          comment: "A proposed change: a widget by its type in another by its type, such as Text and Column.",
          values: { type, parent },
        }),
      replace: (type: string) =>
        i18n._({
          id: "ai.changeReplace",
          message: "Replace {type}",
          comment: "A proposed change: another widget takes the place of the one named by its type.",
          values: { type },
        }),
      move: (type: string, parent: string) =>
        i18n._({
          id: "ai.changeMove",
          message: "Move {type} to {parent}",
          comment: "A proposed change: a widget by its type into another by its type.",
          values: { type, parent },
        }),
      remove: (type: string) =>
        i18n._({
          id: "ai.changeRemove",
          message: "Remove {type}",
          comment: "A proposed change: a widget by its type.",
          values: { type },
        }),
      set: (path: string, type: string) =>
        i18n._({
          id: "ai.changeSet",
          message: "Set {path} of {type}",
          comment: "A proposed change: a property by its name, such as padding, of a widget by its type.",
          values: { path, type },
        }),
      unset: (path: string, type: string) =>
        i18n._({
          id: "ai.changeUnset",
          message: "Clear {path} of {type}",
          comment: "A proposed change: a property by its name of a widget by its type goes back to its default.",
          values: { path, type },
        }),
      addEntry: (name: string, path: string) =>
        i18n._({
          id: "ai.changeAddEntry",
          message: "Add {name} to {path}",
          comment: "A proposed change: a named entry of a list such as the state or the parameters of a screen.",
          values: { name, path },
        }),
      changeEntry: (name: string, path: string) =>
        i18n._({
          id: "ai.changeChangeEntry",
          message: "Change {name} in {path}",
          comment: "A proposed change: a named entry of a list such as the state or the parameters of a screen.",
          values: { name, path },
        }),
      removeEntry: (name: string, path: string) =>
        i18n._({
          id: "ai.changeRemoveEntry",
          message: "Remove {name} from {path}",
          comment: "A proposed change: a named entry of a list such as the state or the parameters of a screen.",
          values: { name, path },
        }),
    },
    /** A document itself, by its kind, where a change names what it is about. */
    whole: {
      page: i18n._({
        id: "ai.thisScreen",
        message: "the screen",
        comment:
          "In a proposed change, in place of a widget's type: the screen itself. Reads 'Set title of the screen'.",
      }),
      component: i18n._({
        id: "ai.thisComponent",
        message: "the component",
        comment: "In a proposed change: the component itself. Reads 'Set description of the component'.",
      }),
      flow: i18n._({
        id: "ai.thisFlow",
        message: "the flow",
        comment: "In a proposed change: the flow itself. Reads 'Set output of the flow'.",
      }),
      plugin: i18n._({
        id: "ai.thisPlugin",
        message: "the plugin",
        comment: "In a proposed change: the plugin itself. Reads 'Set description of the plugin'.",
      }),
      app: i18n._({
        id: "ai.thisApp",
        message: "the app",
        comment: "In a proposed change: the app itself. Reads 'Set description of the app'.",
      }),
    },
    wasIs: (was: string, is: string) =>
      i18n._({
        id: "ai.wasIs",
        message: "{was} → {is}",
        comment: "Under a proposed change: the value before and after.",
        values: { was, is },
      }),
    nothing: i18n._({
      id: "ai.nothing",
      message: "nothing",
      comment: "A value that is not set, before or after a change.",
    }),
    showChange: (change: string) =>
      i18n._({
        id: "ai.showChange",
        message: "Show on the canvas: {change}",
        comment: "Accessible name of a change that can be shown on the canvas.",
        values: { change },
      }),
    marks: {
      added: i18n._({ id: "ai.markAdded", message: "New", comment: "Mark on the canvas at a widget the AI adds." }),
      changed: i18n._({
        id: "ai.markChanged",
        message: "Changed",
        comment: "Mark on the canvas at a widget the AI changes.",
      }),
      moved: i18n._({ id: "ai.markMoved", message: "Moved", comment: "Mark on the canvas at a widget the AI moves." }),
      removed: i18n._({
        id: "ai.markRemoved",
        message: "Removed",
        comment: "Mark on the canvas at a widget the AI removes.",
      }),
    },
    comparison: {
      title: i18n._({
        id: "ai.compareTitle",
        message: "Compare the proposal with the draft",
        comment: "Title of the full-screen comparison.",
      }),
      close: i18n._({ id: "ai.compareClose", message: "Close the comparison", comment: "Button." }),
      documents: i18n._({
        id: "ai.compareDocuments",
        message: "Changed documents",
        comment: "Heading of the list of documents in the comparison.",
      }),
      view: i18n._({
        id: "ai.compareView",
        message: "How to compare",
        comment: "Accessible name of the choice between pictures and JSON.",
      }),
      pictures: i18n._({ id: "ai.comparePictures", message: "Screens", comment: "Choice: compare the drawn screens." }),
      json: i18n._({ id: "ai.compareJson", message: "JSON", comment: "Choice: compare the documents as JSON." }),
      picture: (screen: string, side: string) =>
        i18n._({
          id: "ai.comparePicture",
          message: "{screen}, {side}",
          comment: "Alternative text of a drawn screen: its name, and Before or After.",
          values: { screen, side },
        }),
      absent: i18n._({
        id: "ai.compareAbsent",
        message: "This screen is new.",
        comment: "In place of the picture before the change.",
      }),
      diff: i18n._({
        id: "ai.compareDiff",
        message: "The document before and after the proposal",
        comment: "Accessible name of the JSON comparison.",
      }),
      loading: i18n._({ id: "ai.compareLoading", message: "Loading", comment: "While the comparison is prepared." }),
      nothing: i18n._({
        id: "ai.compareNothing",
        message: "No change is chosen",
        comment: "In place of the comparison when every change is left out.",
      }),
    },
    fromPrompt: i18n._({
      id: "ai.fromPrompt",
      message: "From an AI prompt",
      comment: "Choice in the dialogs for a new screen and a new plugin: the assistant makes it from a description.",
    }),
  };
}

export type AiMessages = ReturnType<typeof aiMessages>;
