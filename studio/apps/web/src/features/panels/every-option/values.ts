// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * What an editor cannot decide on its own, named with its reason. An entry is left out of the validator check only;
 * its editor is still pressed.
 */

/** Text that names something else in the app: the check types a name that exists nowhere, so it is not validated. */
export const REFERENCES: Readonly<Record<string, string>> = {
  "DataScope.source": "names a data source of the plugin",
  "FileUploader.dataSource": "names a data source of the plugin",
  "NativeSlot.name": "names a native slot of the host app",
  "DragTarget.dataType": "names a type of the app",
  "DragTarget.accepts": "a value of the widget's type parameter, which dataType names",
  "Draggable.data": "a value of the widget's type parameter",
  timeline: "names a timeline of the page",
  tileUrlTemplate: "needs attribution beside it, a rule over two properties",
};

/** Whether the value of `widget.prop` is left to the person. */
export const isReference = (widget: string, prop: string): boolean =>
  (REFERENCES[`${widget}.${prop}`] ?? REFERENCES[prop]) !== undefined;

/** Refusals that are the compiler asking the person for more, not an editor writing wrongly. */
export const ASKS: readonly string[] = [
  // A list of `T` emptied of its sample entries has no item type until it is bound to data.
  "the item type of",
];
