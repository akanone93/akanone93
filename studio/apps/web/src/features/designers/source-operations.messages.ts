// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { I18n } from "@lingui/core";

/** Messages of a data source's operations, events and streams (DAT-012, DAT-020, DAT-031, ACT-002). */
export function operationMessages(i18n: I18n) {
  return {
    operations: i18n._({
      id: "designers.source.operations",
      message: "Operations",
      comment: "Heading of the further requests of an API that actions run.",
    }),
    operationsHelp: i18n._({
      id: "designers.source.operationsHelp",
      message:
        "Further requests to this API, such as saving or deleting. The apiCall step of an action graph runs one.",
      comment: "Help over the operations of a data source. apiCall is the name of a step and stays as it is.",
    }),
    operationAdd: i18n._({
      id: "designers.source.operationAdd",
      message: "Add operation",
      comment: "Button that adds an operation to a data source.",
    }),
    operationName: i18n._({
      id: "designers.source.operationName",
      message: "Operation name",
      comment: "Label of the name of an operation.",
    }),
    operationNameBad: i18n._({
      id: "designers.source.operationNameBad",
      message: "Start with a small letter and use only letters and digits.",
      comment: "Error under an operation name that is not lowerCamelCase.",
    }),
    operationNameTaken: i18n._({
      id: "designers.source.operationNameTaken",
      message: "Another operation has this name.",
      comment: "Error under an operation name that is used twice.",
    }),
    operationPathHelp: (brace: string) =>
      i18n._({
        id: "designers.source.operationPathHelp",
        message: "A name in braces, such as {brace}, takes the input's field of that name.",
        values: { brace },
        comment: "Help under the path of an operation; {brace} is an example like /tasks/{id}.",
      }),
    operationQuery: i18n._({
      id: "designers.source.operationQuery",
      message: "Query or mutation",
      comment: "Label of the GraphQL document of an operation.",
    }),
    operationQueryHelp: i18n._({
      id: "designers.source.operationQueryHelp",
      message: "The fields of the input are its variables.",
      comment: "Help under the GraphQL document of an operation.",
    }),
    operationInput: i18n._({
      id: "designers.source.operationInput",
      message: "Input",
      comment: "Label of the type an operation takes.",
    }),
    operationInputHelp: i18n._({
      id: "designers.source.operationInputHelp",
      message: "One of your object types. Fields the path does not use are sent as a JSON body.",
      comment: "Help under the type an operation takes.",
    }),
    operationNothing: i18n._({
      id: "designers.source.operationNothing",
      message: "Nothing",
      comment: "Choice: an operation takes no input.",
    }),
    operationOutput: i18n._({
      id: "designers.source.operationOutput",
      message: "Output",
      comment: "Label of the type an operation returns.",
    }),
    operationHeaders: i18n._({
      id: "designers.source.operationHeaders",
      message: "Headers of the operation",
      comment: "Label of the headers only one operation sends.",
    }),
    asSource: i18n._({
      id: "designers.source.asSource",
      message: "As the source",
      comment: "Choice: an operation uses the setting of its data source.",
    }),
    offline: i18n._({
      id: "designers.source.offline",
      message: "Queue while offline",
      comment: "Label of the choice whether an operation waits for the connection.",
    }),
    offlineHelp: i18n._({
      id: "designers.source.offlineHelp",
      message: "The change is sent when the connection is back. Only for changes that are safe to apply later.",
      comment: "Help under the choice whether an operation waits for the connection.",
    }),
    offlineAll: i18n._({
      id: "designers.source.offlineAll",
      message: "Queue changes while offline",
      comment: "Label of the switch that lets every changing operation of a source wait for the connection.",
    }),
    offlineAllHelp: i18n._({
      id: "designers.source.offlineAllHelp",
      message: "For every operation that changes data; each can decide for itself.",
      comment: "Help beside the switch that lets every changing operation wait for the connection.",
    }),
    transfer: i18n._({
      id: "designers.source.transfer",
      message: "File",
      comment: "Label of the choice whether an operation uploads or downloads a file.",
    }),
    transferNone: i18n._({
      id: "designers.source.transferNone",
      message: "No file",
      comment: "Choice: an operation transfers no file.",
    }),
    transferUpload: i18n._({
      id: "designers.source.transferUpload",
      message: "Upload a file",
      comment: "Choice: an operation uploads a file.",
    }),
    transferDownload: i18n._({
      id: "designers.source.transferDownload",
      message: "Download a file",
      comment: "Choice: an operation downloads a file.",
    }),
    fileParam: i18n._({
      id: "designers.source.fileParam",
      message: "Input field with the file",
      comment: "Label of the input's field that names the file of an upload or download.",
    }),
    fileParamHelp: i18n._({
      id: "designers.source.fileParamHelp",
      message: "A text field of the input: the path of the file to upload, or the name to save a download under.",
      comment: "Help under the input's field that names the file.",
    }),
    uploadBody: i18n._({
      id: "designers.source.uploadBody",
      message: "Send the file",
      comment: "Label of the choice how an upload sends its file.",
    }),
    uploadForm: i18n._({
      id: "designers.source.uploadForm",
      message: "As a form with the other fields",
      comment: "Choice: a multipart upload.",
    }),
    uploadRaw: i18n._({
      id: "designers.source.uploadRaw",
      message: "On its own",
      comment: "Choice: an upload whose body is the file.",
    }),
    uploadField: i18n._({
      id: "designers.source.uploadField",
      message: "Name of the form field",
      comment: "Label of the multipart field that carries the file.",
    }),
    uploadType: i18n._({
      id: "designers.source.uploadType",
      message: "Content type",
      comment: "Label of the media type of a raw upload, e.g. image/png.",
    }),
    events: i18n._({
      id: "designers.source.events",
      message: "When it loads or changes",
      comment: "Heading of what runs on the events of a data source.",
    }),
    eventsHelp: i18n._({
      id: "designers.source.eventsHelp",
      message: "A source loads when a page first shows it. Choose an action graph to run then.",
      comment: "Help over the events of a data source.",
    }),
    eventsStreamHelp: i18n._({
      id: "designers.source.eventsStreamHelp",
      message:
        "The subscribe step of an action graph opens a stream, and it closes with its page. Choose an action graph to run on its messages.",
      comment: "Help over the events of a stream. subscribe is the name of a step and stays as it is.",
    }),
    eventsNoGraphs: i18n._({
      id: "designers.source.eventsNoGraphs",
      message: "The plugin has no action graph yet. Add one in the Action graph editor.",
      comment: "Shown when there is no action graph to choose.",
    }),
    eventNothing: i18n._({
      id: "designers.source.eventNothing",
      message: "Nothing",
      comment: "Choice: an event runs no action graph.",
    }),
    eventInline: i18n._({
      id: "designers.source.eventInline",
      message: "Its own steps",
      comment: "Choice: an event runs steps written in the plugin document itself.",
    }),
    event_onLoaded: i18n._({
      id: "designers.source.event_onLoaded",
      message: "When it has loaded",
      comment: "Event of a data source (onLoaded).",
    }),
    event_onFailed: i18n._({
      id: "designers.source.event_onFailed",
      message: "When it fails",
      comment: "Event of a data source (onFailed).",
    }),
    event_onMessage: i18n._({
      id: "designers.source.event_onMessage",
      message: "When a message arrives",
      comment: "Event of a stream (onMessage).",
    }),
    event_onProgress: i18n._({
      id: "designers.source.event_onProgress",
      message: "While a file is transferred",
      comment: "Event of a file transfer (onProgress).",
    }),
    event_onSynced: i18n._({
      id: "designers.source.event_onSynced",
      message: "When a queued change was sent",
      comment: "Event of a queued change (onSynced).",
    }),
    event_onSyncFailed: i18n._({
      id: "designers.source.event_onSyncFailed",
      message: "When a queued change is refused",
      comment: "Event of a queued change (onSyncFailed).",
    }),
    event_onConflict: i18n._({
      id: "designers.source.event_onConflict",
      message: "When a queued change conflicts",
      comment: "Event of a queued change (onConflict).",
    }),
    query: i18n._({
      id: "designers.source.query",
      message: "Query",
      comment: "Label of the GraphQL document of a data source.",
    }),
    queryHelp: i18n._({
      id: "designers.source.queryHelp",
      message: "The document the source sends; the parameters are its variables.",
      comment: "Help under the GraphQL document of a data source.",
    }),
    subscription: i18n._({
      id: "designers.source.subscription",
      message: "Live updates",
      comment: "Heading of the subscription of a GraphQL data source.",
    }),
    subscriptionQuery: i18n._({
      id: "designers.source.subscriptionQuery",
      message: "Subscription",
      comment: "Label of the GraphQL subscription document.",
    }),
    subscriptionHelp: i18n._({
      id: "designers.source.subscriptionHelp",
      message:
        "Starts with subscription. The subscribe step of an action graph opens it, and each message becomes the source's value.",
      comment: "Help under the GraphQL subscription document. subscribe is the name of a step and stays as it is.",
    }),
    connect: i18n._({
      id: "designers.source.connect",
      message: "Message after connecting",
      comment: "Heading of the message a WebSocket sends after each connection.",
    }),
    connectHelp: i18n._({
      id: "designers.source.connectHelp",
      message: "Sent as JSON each time the connection opens, such as the channel to listen to.",
      comment: "Help over the message a WebSocket sends after each connection.",
    }),
    connectAdd: i18n._({
      id: "designers.source.connectAdd",
      message: "Add field",
      comment: "Button that adds a field to the message a WebSocket sends.",
    }),
  };
}
