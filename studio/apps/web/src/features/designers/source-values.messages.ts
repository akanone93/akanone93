// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { I18n } from "@lingui/core";

/** Messages of the fields of a database source (DB-006) and of the editor of typed values. */
export function valueMessages(i18n: I18n) {
  return {
    collection: i18n._({
      id: "designers.source.collection",
      message: "Collection",
      comment: "Label of the list that chooses a database collection.",
    }),
    collectionChoose: i18n._({
      id: "designers.source.collectionChoose",
      message: "Choose a collection",
      comment: "Placeholder of the list of collections.",
    }),
    collectionNone: i18n._({
      id: "designers.source.collectionNone",
      message: "There is no collection yet. Add one in the DB schema designer.",
      comment: "Help under the list of collections when there is none.",
    }),
    filter: i18n._({
      id: "designers.source.filter",
      message: "Filter",
      comment: "Heading of the conditions that choose records.",
    }),
    filterHelp: i18n._({
      id: "designers.source.filterHelp",
      message: "Without a condition the source has every record of the collection.",
      comment: "Help over the conditions of a database source.",
    }),
    filterAdd: i18n._({
      id: "designers.source.filterAdd",
      message: "Add condition",
      comment: "Button that adds a condition to a filter.",
    }),
    filterAddGroup: i18n._({
      id: "designers.source.filterAddGroup",
      message: "Add group",
      comment: "Button that adds a group of conditions to a filter.",
    }),
    filterGroup: i18n._({
      id: "designers.source.filterGroup",
      message: "Conditions",
      comment: "Accessible name of a group of conditions.",
    }),
    filterMatch: i18n._({
      id: "designers.source.filterMatch",
      message: "Records match",
      comment: "Label of the choice between all, any and none of the conditions of a group.",
    }),
    filterAll: i18n._({
      id: "designers.source.filterAll",
      message: "All of these",
      comment: "Choice: every condition of the group holds.",
    }),
    filterAny: i18n._({
      id: "designers.source.filterAny",
      message: "Any of these",
      comment: "Choice: at least one condition of the group holds.",
    }),
    filterNot: i18n._({
      id: "designers.source.filterNot",
      message: "Not this",
      comment: "Choice: the condition in the group does not hold.",
    }),
    filterRemoveGroup: i18n._({
      id: "designers.source.filterRemoveGroup",
      message: "Remove group",
      comment: "Button that removes a group of conditions.",
    }),
    filterRemove: i18n._({
      id: "designers.source.filterRemove",
      message: "Remove condition",
      comment: "Button that removes a condition.",
    }),
    filterField: i18n._({
      id: "designers.source.filterField",
      message: "Field",
      comment: "Label of the field a condition compares.",
    }),
    filterOp: i18n._({
      id: "designers.source.filterOp",
      message: "Comparison",
      comment: "Label of the operator of a condition.",
    }),
    filterWith: i18n._({
      id: "designers.source.filterWith",
      message: "Compare with",
      comment: "Label of the choice between a fixed value and a parameter in a condition.",
    }),
    filterLiteral: i18n._({
      id: "designers.source.filterLiteral",
      message: "A value",
      comment: "Choice: a condition compares with a fixed value.",
    }),
    filterParam: i18n._({
      id: "designers.source.filterParam",
      message: "A parameter",
      comment: "Choice: a condition compares with a parameter of the source.",
    }),
    filterParamName: i18n._({
      id: "designers.source.filterParamName",
      message: "Parameter",
      comment: "Label of the list of parameters a condition can compare with.",
    }),
    filterValue: i18n._({
      id: "designers.source.filterValue",
      message: "Value",
      comment: "Label of the value a condition compares with.",
    }),
    filterValues: i18n._({
      id: "designers.source.filterValues",
      message: "Values, separated by commas",
      comment: "Label of the list of values a condition compares with.",
    }),
    op_eq: i18n._({
      id: "designers.source.op_eq",
      message: "is",
      comment: "Comparison: equal.",
    }),
    op_ne: i18n._({
      id: "designers.source.op_ne",
      message: "is not",
      comment: "Comparison: not equal.",
    }),
    op_lt: i18n._({
      id: "designers.source.op_lt",
      message: "is less than",
      comment: "Comparison: less than.",
    }),
    op_le: i18n._({
      id: "designers.source.op_le",
      message: "is at most",
      comment: "Comparison: less than or equal.",
    }),
    op_gt: i18n._({
      id: "designers.source.op_gt",
      message: "is more than",
      comment: "Comparison: greater than.",
    }),
    op_ge: i18n._({
      id: "designers.source.op_ge",
      message: "is at least",
      comment: "Comparison: greater than or equal.",
    }),
    op_in: i18n._({
      id: "designers.source.op_in",
      message: "is one of",
      comment: "Comparison: equal to one of a list.",
    }),
    op_contains: i18n._({
      id: "designers.source.op_contains",
      message: "contains",
      comment: "Comparison: the text contains another.",
    }),
    op_startsWith: i18n._({
      id: "designers.source.op_startsWith",
      message: "starts with",
      comment: "Comparison: the text starts with another.",
    }),
    op_isNull: i18n._({
      id: "designers.source.op_isNull",
      message: "is empty",
      comment: "Comparison: the field has no value.",
    }),
    op_notNull: i18n._({
      id: "designers.source.op_notNull",
      message: "is not empty",
      comment: "Comparison: the field has a value.",
    }),
    orderBy: i18n._({
      id: "designers.source.orderBy",
      message: "Sort by",
      comment: "Label of the field records are sorted by.",
    }),
    orderNone: i18n._({
      id: "designers.source.orderNone",
      message: "No order",
      comment: "Choice: records are not sorted.",
    }),
    descending: i18n._({
      id: "designers.source.descending",
      message: "Largest or latest first",
      comment: "Label of the switch that reverses the sort order.",
    }),
    limit: i18n._({
      id: "designers.source.limit",
      message: "At most",
      comment: "Label of the largest number of records a source has.",
    }),
    limitHelp: (max: string) =>
      i18n._({
        id: "designers.source.limitHelp",
        message: "The number of records. Empty means all, up to {max}.",
        values: { max },
        comment: "Help under the largest number of records; {max} is the limit.",
      }),
    offset: i18n._({
      id: "designers.source.offset",
      message: "Skip the first",
      comment: "Label of the number of records left out at the start.",
    }),
    value: i18n._({
      id: "designers.source.value",
      message: "Value",
      comment: "Label of the data of a source with fixed data.",
    }),
    valueHelp: i18n._({
      id: "designers.source.valueHelp",
      message: "This data ships with the app and is there without a request.",
      comment: "Help under the data of a source with fixed data.",
    }),
    asJson: i18n._({
      id: "designers.source.asJson",
      message: "Edit as JSON",
      comment: "Button that shows a value as JSON text.",
    }),
    asForm: i18n._({
      id: "designers.source.asForm",
      message: "Edit in a form",
      comment: "Button that shows a value as fields.",
    }),
    jsonOf: (field: string) =>
      i18n._({
        id: "designers.source.jsonOf",
        message: "{field} (JSON)",
        values: { field },
        comment: "Label of the text area that holds a value as JSON; {field} is its label.",
      }),
    jsonInvalid: i18n._({
      id: "designers.source.jsonInvalid",
      message: "This is not valid JSON.",
      comment: "Error under a text area whose text is not JSON.",
    }),
    item: (row: string) =>
      i18n._({
        id: "designers.source.item",
        message: "Item {row}",
        values: { row },
        comment: "Label of one item of a list; {row} is its number.",
      }),
    itemAdd: i18n._({
      id: "designers.source.itemAdd",
      message: "Add item",
      comment: "Button that adds an item to a list.",
    }),
    itemRemove: (row: string) =>
      i18n._({
        id: "designers.source.itemRemove",
        message: "Remove item {row}",
        values: { row },
        comment: "Accessible name of the button that removes an item of a list; {row} is its number.",
      }),
    listEmpty: i18n._({
      id: "designers.source.listEmpty",
      message: "The list is empty.",
      comment: "Shown for a list without items.",
    }),
  };
}
