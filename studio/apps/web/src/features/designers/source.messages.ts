// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { I18n } from "@lingui/core";
import { loadingMessages } from "./source-loading.messages.ts";
import { operationMessages } from "./source-operations.messages.ts";
import { requestMessages } from "./source-request.messages.ts";
import { valueMessages } from "./source-values.messages.ts";

/** Messages of the data source designer's form (STU-063, DAT-001). */
export function sourceMessages(i18n: I18n) {
  return {
    ...requestMessages(i18n),
    ...loadingMessages(i18n),
    ...operationMessages(i18n),
    ...valueMessages(i18n),
    essentials: i18n._({
      id: "designers.source.essentials",
      message: "Configuration",
      comment: "Heading of the fields that say where a data source's data comes from.",
    }),
    kindRest: i18n._({
      id: "designers.source.kindRest",
      message: "REST API",
      comment: "Kind of data source: a REST API that answers JSON.",
    }),
    kindGraphql: i18n._({
      id: "designers.source.kindGraphql",
      message: "GraphQL API",
      comment: "Kind of data source: a GraphQL API.",
    }),
    kindWebsocket: i18n._({
      id: "designers.source.kindWebsocket",
      message: "WebSocket stream",
      comment: "Kind of data source: messages over a WebSocket.",
    }),
    kindSse: i18n._({
      id: "designers.source.kindSse",
      message: "Server-sent events",
      comment: "Kind of data source: a stream of server-sent events (SSE).",
    }),
    kindFunction: i18n._({
      id: "designers.source.kindFunction",
      message: "Plux Function",
      comment: "Kind of data source: a Plux Function. Plux Function is a product name.",
    }),
    kindDatabase: i18n._({
      id: "designers.source.kindDatabase",
      message: "On-device database",
      comment: "Kind of data source: a query over a collection of the on-device database.",
    }),
    kindStatic: i18n._({
      id: "designers.source.kindStatic",
      message: "Fixed data",
      comment: "Kind of data source: data written in the plugin itself.",
    }),
    typeOf: (field: string) =>
      i18n._({
        id: "designers.source.typeOf",
        message: "{field}: type",
        values: { field },
        comment:
          "Accessible name of the list that chooses a type for a field; {field} is the field's label, e.g. Value type.",
      }),
    typeShapeOf: (field: string) =>
      i18n._({
        id: "designers.source.typeShapeOf",
        message: "{field}: one or many",
        values: { field },
        comment:
          "Accessible name of the choice between one value, a list and a map; {field} is the field's label, e.g. Value type.",
      }),
    typeSingle: i18n._({
      id: "designers.source.typeSingle",
      message: "One",
      comment: "Choice: the type is a single value.",
    }),
    typeList: i18n._({
      id: "designers.source.typeList",
      message: "A list of",
      comment: "Choice: the type is a list of values.",
    }),
    typeMap: i18n._({
      id: "designers.source.typeMap",
      message: "A map of",
      comment: "Choice: the type is a map from text keys to values.",
    }),
    typeSingleNull: i18n._({
      id: "designers.source.typeSingleNull",
      message: "One or nothing",
      comment: "Choice: the type is a single value that may be missing.",
    }),
    typeListNull: i18n._({
      id: "designers.source.typeListNull",
      message: "A list or nothing",
      comment: "Choice: the type is a list that may be missing.",
    }),
    typeMapNull: i18n._({
      id: "designers.source.typeMapNull",
      message: "A map or nothing",
      comment: "Choice: the type is a map that may be missing.",
    }),
    typeNone: i18n._({
      id: "designers.source.typeNone",
      message: "None",
      comment: "Choice in a list of types: no type.",
    }),
    typeHelp: i18n._({
      id: "designers.source.typeHelp",
      message: "What the app reads from this source. Declare your own types under Editors › Data › Types.",
      comment: "Help under the type of a data source.",
    }),
    cancel: i18n._({
      id: "designers.source.cancel",
      message: "Cancel",
      comment: "Button that closes the fields for a new entry without adding it.",
    }),
    rowName: (row: string) =>
      i18n._({
        id: "designers.source.rowName",
        message: "Name of entry {row}",
        values: { row },
        comment: "Label of the name of one row of parameters or headers; {row} is its number.",
      }),
    rowKind: (name: string) =>
      i18n._({
        id: "designers.source.rowKind",
        message: "Kind of {name}",
        values: { name },
        comment: "Label of the list that says what a parameter's value is; {name} is the parameter.",
      }),
    rowValue: (name: string) =>
      i18n._({
        id: "designers.source.rowValue",
        message: "Value of {name}",
        values: { name },
        comment: "Label of the value of one parameter or header; {name} is its name.",
      }),
    rowRemove: (name: string) =>
      i18n._({
        id: "designers.source.rowRemove",
        message: "Remove {name}",
        values: { name },
        comment: "Accessible name of the button that removes a parameter, header or operation; {name} is its name.",
      }),
    rowNameTaken: i18n._({
      id: "designers.source.rowNameTaken",
      message: "Another entry has this name.",
      comment: "Error under a name that is used twice.",
    }),
    rowNameEmpty: i18n._({
      id: "designers.source.rowNameEmpty",
      message: "Give it a name.",
      comment: "Error under an empty name.",
    }),
    modeText: i18n._({
      id: "designers.source.modeText",
      message: "Text",
      comment: "Choice: a value is text.",
    }),
    modeNumber: i18n._({
      id: "designers.source.modeNumber",
      message: "Number",
      comment: "Choice: a value is a number.",
    }),
    modeBool: i18n._({
      id: "designers.source.modeBool",
      message: "Yes or no",
      comment: "Choice: a value is true or false.",
    }),
    modeExpr: i18n._({
      id: "designers.source.modeExpr",
      message: "Expression",
      comment: "Choice: a value is a PXL expression.",
    }),
    modeJson: i18n._({
      id: "designers.source.modeJson",
      message: "JSON",
      comment: "Choice: a value is written as JSON.",
    }),
    yes: i18n._({
      id: "designers.source.yes",
      message: "Yes",
      comment: "Choice: true.",
    }),
    no: i18n._({
      id: "designers.source.no",
      message: "No",
      comment: "Choice: false.",
    }),
    mock: i18n._({
      id: "designers.source.mock",
      message: "Mock value",
      comment: "Label of the design-time mock of a data source when it is edited in a form.",
    }),
    functionNote: i18n._({
      id: "designers.source.functionNote",
      message:
        "Plux apps do not load a data source from a function yet, so this source stays empty on a device. Call the function from an action instead and keep what it returns in the state.",
      comment: "Note shown for a data source of the kind Plux Function.",
    }),
    unready: (count: number) =>
      i18n._({
        id: "designers.source.unready",
        message: "You can apply it, but {count, plural, one {# problem stops} other {# problems stop}} a release.",
        values: { count },
        comment: "Status when the draft can be saved but the compiler would refuse to publish it.",
      }),
    sectionProblems: (count: number) =>
      i18n._({
        id: "designers.source.sectionProblems",
        message: "{count, plural, one {# problem} other {# problems}}",
        values: { count },
        comment: "Badge on a closed section that has problems.",
      }),
    sectionSet: (count: number) =>
      i18n._({
        id: "designers.source.sectionSet",
        message: "{count, plural, one {# set} other {# set}}",
        values: { count },
        comment: "Badge on a closed section: how many of its entries are filled in.",
      }),
    extra: i18n._({
      id: "designers.source.extra",
      message: "Settings Studio does not know",
      comment: "Heading of the configuration entries no field edits.",
    }),
    extraHelp: i18n._({
      id: "designers.source.extraHelp",
      message:
        "They were written by an import or as JSON and are kept as they are. The compiler refuses names it does not know.",
      comment: "Help over the configuration entries no field edits.",
    }),
  };
}

export type SourceMessages = ReturnType<typeof sourceMessages>;
