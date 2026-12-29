// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { I18n } from "@lingui/core";

/** Messages of the declared types of a plugin or the app (SCH-010, STU-072). */
export function typesMessages(i18n: I18n) {
  return {
    heading: i18n._({
      id: "types.heading",
      message: "Types",
      comment: "Heading of the list of the object types and enums a plugin or the app declares.",
    }),
    none: i18n._({
      id: "types.none",
      message: "No types yet. A type names an object with its fields, or the values an enum can take.",
      comment: "Shown when the plugin or the app declares no type.",
    }),
    newType: i18n._({
      id: "types.newType",
      message: "New type",
      comment: "Button and title of the dialog that declares a new type.",
    }),
    edit: (name: string) =>
      i18n._({
        id: "types.edit",
        message: "Edit type {name}",
        values: { name },
        comment: "Accessible name of a type in the list and title of its dialog; {name} is the type's name.",
      }),
    rename: (name: string) =>
      i18n._({
        id: "types.rename",
        message: "Rename type {name}",
        values: { name },
        comment: "Accessible name of the button and title of the dialog that renames a type.",
      }),
    remove: (name: string) =>
      i18n._({
        id: "types.remove",
        message: "Delete type {name}",
        values: { name },
        comment: "Accessible name of the button that deletes a type.",
      }),
    name: i18n._({ id: "types.name", message: "Name", comment: "Label of the name of a type, a field or a value." }),
    nameHelp: i18n._({
      id: "types.nameHelp",
      message: "Letters and digits starting with a capital letter, such as LoanOffer.",
      comment: "Help under the name of a new type.",
    }),
    nameForm: i18n._({
      id: "types.nameForm",
      message: "Use letters and digits only, starting with a capital letter, 64 characters at most.",
      comment: "Error under the name of a type.",
    }),
    nameTaken: (name: string) =>
      i18n._({
        id: "types.nameTaken",
        message: "There is already a type named {name} in this plugin or the app.",
        values: { name },
        comment: "Error under the name of a type; a plugin's types and the app's share their names.",
      }),
    nameReserved: (name: string) =>
      i18n._({
        id: "types.nameReserved",
        message: "{name} is the name of a built-in type.",
        values: { name },
        comment: "Error under the name of a type.",
      }),
    kind: i18n._({ id: "types.kind", message: "Kind", comment: "Label of the choice between an object and an enum." }),
    object: i18n._({
      id: "types.object",
      message: "Object with fields",
      comment: "Choice of the kind of a new type, and its mark in the list.",
    }),
    enumKind: i18n._({
      id: "types.enumKind",
      message: "Enum of values",
      comment: "Choice of the kind of a new type: a fixed list of names.",
    }),
    description: i18n._({
      id: "types.description",
      message: "Description",
      comment: "Label of the optional description of a type or a field.",
    }),
    fields: i18n._({ id: "types.fields", message: "Fields", comment: "Heading of an object type's fields." }),
    values: i18n._({ id: "types.values", message: "Values", comment: "Heading of an enum's values." }),
    field: (number: string) =>
      i18n._({
        id: "types.field",
        message: "Field {number}",
        values: { number },
        comment: "Name of the group of a field that has no name yet; {number} is its place.",
      }),
    value: (number: string) =>
      i18n._({
        id: "types.value",
        message: "Value {number}",
        values: { number },
        comment: "Accessible name of one value of an enum; {number} is its place.",
      }),
    addField: i18n._({
      id: "types.addField",
      message: "Add field",
      comment: "Button that adds a field to an object type.",
    }),
    addValue: i18n._({ id: "types.addValue", message: "Add value", comment: "Button that adds a value to an enum." }),
    removeField: (name: string) =>
      i18n._({
        id: "types.removeField",
        message: "Remove field {name}",
        values: { name },
        comment: "Accessible name of the button that removes a field.",
      }),
    removeValue: (name: string) =>
      i18n._({
        id: "types.removeValue",
        message: "Remove value {name}",
        values: { name },
        comment: "Accessible name of the button that removes a value of an enum.",
      }),
    fieldForm: i18n._({
      id: "types.fieldForm",
      message: "Use letters and digits only, starting with a small letter, 64 characters at most.",
      comment: "Error under the name of a field.",
    }),
    valueForm: i18n._({
      id: "types.valueForm",
      message: "Use letters and digits only, starting with a letter, 64 characters at most.",
      comment: "Error under a value of an enum.",
    }),
    partTaken: i18n._({
      id: "types.partTaken",
      message: "This type already has one of this name.",
      comment: "Error under a field or a value whose name another one of the type has.",
    }),
    fieldType: i18n._({ id: "types.fieldType", message: "Type", comment: "Label of the type of a field." }),
    sensitive: i18n._({
      id: "types.sensitive",
      message: "Sensitive: never in logs, analytics or replays",
      comment: "Checkbox of a field whose value must not be recorded.",
    }),
    incompleteFields: i18n._({
      id: "types.incompleteFields",
      message: "Give every field a name to go on.",
      comment: "Shown beside the disabled button while a field has no name.",
    }),
    incompleteValues: i18n._({
      id: "types.incompleteValues",
      message: "An enum needs at least one value, and every value a name.",
      comment: "Shown beside the disabled button while an enum has no value or one without a name.",
    }),
    create: i18n._({ id: "types.create", message: "Create", comment: "Button that declares the new type." }),
    save: i18n._({ id: "types.save", message: "Save", comment: "Button that writes the changes of a type." }),
    renameHelp: i18n._({
      id: "types.renameHelp",
      message: "Everything that uses this type follows the new name.",
      comment: "Help under the new name of a type.",
    }),
    renameAction: i18n._({ id: "types.renameAction", message: "Rename", comment: "Button that renames the type." }),
    deleteTitle: (name: string) =>
      i18n._({
        id: "types.deleteTitle",
        message: "Delete type {name}?",
        values: { name },
        comment: "Title of the question asked before a type is deleted.",
      }),
    deleteText: i18n._({
      id: "types.deleteText",
      message: "Nothing in the app uses it.",
      comment: "Text of the question asked before a type is deleted.",
    }),
    deleteAction: i18n._({ id: "types.deleteAction", message: "Delete", comment: "Button that deletes the type." }),
    cancel: i18n._({ id: "types.cancel", message: "Cancel", comment: "Button that closes a type dialog unchanged." }),
    close: i18n._({
      id: "types.close",
      message: "Close",
      comment: "Accessible name of the button that closes a type dialog.",
    }),
    appTitle: i18n._({
      id: "types.appTitle",
      message: "App types",
      comment: "Title of the dialog on the app canvas with the types every plugin of the app can use.",
    }),
    appIntro: i18n._({
      id: "types.appIntro",
      message: "Every plugin of the app can use these types.",
      comment: "Introduction of the app's types.",
    }),
  };
}

export type TypesMessages = ReturnType<typeof typesMessages>;
