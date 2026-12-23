// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { I18n } from "@lingui/core";
import type { Direction } from "./host-events.ts";

/** Messages of the form with the events the app and its host send each other (HST-013). */
export function hostEventsMessages(i18n: I18n) {
  return {
    title: i18n._({
      id: "hostEvents.title",
      message: "Host events",
      comment: "Title of the dialog with the events the app and the host app around it send each other.",
    }),
    intro: i18n._({
      id: "hostEvents.intro",
      message:
        "Events between the app and the host app it runs in. A step emitHostEvent sends one; the app's own logic handles one the host sends.",
      comment:
        "Text under the title of the host events dialog. emitHostEvent is an action's name; do not translate it.",
    }),
    none: i18n._({
      id: "hostEvents.none",
      message: "No host events yet.",
      comment: "Shown when the app declares no host event.",
    }),
    add: i18n._({ id: "hostEvents.add", message: "Add host event", comment: "Button that declares another one." }),
    name: i18n._({
      id: "hostEvents.name",
      message: "Host event name",
      comment: "Label of the field with a host event's name.",
    }),
    nameForm: i18n._({
      id: "hostEvents.nameForm",
      message: "Start with a small letter, such as jobStarted; letters and digits only, 64 characters at most.",
      comment: "Error under the name of a host event or of one of its fields. Do not translate the example.",
    }),
    nameTaken: (name: string) =>
      i18n._({
        id: "hostEvents.nameTaken",
        message: "The name {name} is already used here.",
        values: { name },
        comment: "Error under the name of a host event, or of a field, that another one has.",
      }),
    remove: (name: string) =>
      i18n._({
        id: "hostEvents.remove",
        message: "Remove host event {name}",
        values: { name },
        comment: "Accessible name of the button that removes a host event.",
      }),
    used: i18n._({
      id: "hostEvents.used",
      message: "A plugin sends this event, so its name stays and it cannot be removed.",
      comment: "Under a host event that a step of a plugin sends.",
    }),
    direction: i18n._({
      id: "hostEvents.direction",
      message: "Direction",
      comment: "Label of the list that says who sends a host event.",
    }),
    directionOption: (direction: Direction) =>
      i18n._({
        id: "hostEvents.directionOption",
        message: "{direction, select, toHost {To the host app} toPlux {From the host app} other {Both ways}}",
        values: { direction },
        comment: "Who sends a host event: the app's plugins, the host app, or both.",
      }),
    fieldName: i18n._({
      id: "hostEvents.fieldName",
      message: "Field name",
      comment: "Label of the name of a value a host event carries.",
    }),
    fieldType: i18n._({
      id: "hostEvents.fieldType",
      message: "Type",
      comment: "Label of the type of a value a host event carries.",
    }),
    addField: i18n._({
      id: "hostEvents.addField",
      message: "Add field",
      comment: "Button that adds a value a host event carries.",
    }),
    addFieldTo: (name: string) =>
      i18n._({
        id: "hostEvents.addFieldTo",
        message: "Add a field to {name}",
        values: { name },
        comment: "Accessible name of the button that adds a value the host event {name} carries.",
      }),
    removeField: (name: string) =>
      i18n._({
        id: "hostEvents.removeField",
        message: "Remove field {name}",
        values: { name },
        comment: "Accessible name of the button that removes a value a host event carries.",
      }),
    close: i18n._({
      id: "hostEvents.close",
      message: "Close",
      comment: "Accessible name of the button that closes the host events dialog.",
    }),
  };
}
