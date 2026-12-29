// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { I18n } from "@lingui/core";

/** Messages of the events a plugin's components declare (SCH-030, STU-065): the list of components and its dialog. */
export function componentEventsMessages(i18n: I18n) {
  return {
    heading: i18n._({
      id: "componentEvents.heading",
      message: "Components",
      comment: "Heading of the list of a plugin's own components in the Editors pane.",
    }),
    none: i18n._({
      id: "componentEvents.none",
      message: "This plugin has no components of its own.",
      comment: "Shown in the Editors pane when the plugin's documents hold no component.",
    }),
    count: (events: number) =>
      i18n._({
        id: "componentEvents.count",
        message: "{events, plural, =0 {No events} one {# event} other {# events}}",
        values: { events },
        comment: "Beside a component in the list: how many events it declares.",
      }),
    edit: (name: string) =>
      i18n._({
        id: "componentEvents.edit",
        message: "Edit the events of {name}",
        values: { name },
        comment: "Accessible name of a component in the list: opens the dialog with its events; {name} is its name.",
      }),
    actions: (name: string) =>
      i18n._({
        id: "componentEvents.actions",
        message: "Edit the actions of {name}",
        values: { name },
        comment:
          "Accessible name of the button that opens the action graph editor on a component's widgets; {name} is the component's name.",
      }),
    actionsTitle: (name: string) =>
      i18n._({
        id: "componentEvents.actionsTitle",
        message: "Actions of {name}",
        values: { name },
        comment: "Title of the action graph editor when it edits the widgets of a component; {name} is its name.",
      }),
    title: (name: string) =>
      i18n._({
        id: "componentEvents.title",
        message: "Events of {name}",
        values: { name },
        comment: "Title of the dialog with the events a component declares; {name} is the component's name.",
      }),
    intro: i18n._({
      id: "componentEvents.intro",
      message:
        "A step emitEvent in the component sends one of these events. Each place that uses the component decides what happens then.",
      comment: "Text under the title of the events dialog. emitEvent is the name of an action; do not translate it.",
    }),
    noEvents: i18n._({
      id: "componentEvents.noEvents",
      message: "No events yet.",
      comment: "Shown in the events dialog of a component that declares none.",
    }),
    name: i18n._({
      id: "componentEvents.name",
      message: "Event name",
      comment: "Label of the field with an event's name.",
    }),
    nameForm: i18n._({
      id: "componentEvents.nameForm",
      message:
        "Start with on and a capital letter, such as onSelected; letters and digits only, 64 characters at most.",
      comment: "Error under an event's name. The word on is literal; do not translate it or the example.",
    }),
    nameTaken: (name: string) =>
      i18n._({
        id: "componentEvents.nameTaken",
        message: "The component already has an event {name}.",
        values: { name },
        comment: "Error under an event's name that another event of the component has.",
      }),
    payload: i18n._({
      id: "componentEvents.payload",
      message: "Payload",
      comment: "Label of the type of the value an event carries.",
    }),
    add: i18n._({
      id: "componentEvents.add",
      message: "Add event",
      comment: "Button that declares another event of the component.",
    }),
    remove: (name: string) =>
      i18n._({
        id: "componentEvents.remove",
        message: "Remove event {name}",
        values: { name },
        comment: "Accessible name of the button that removes an event of the component.",
      }),
    close: i18n._({
      id: "componentEvents.close",
      message: "Close",
      comment: "Accessible name of the button that closes the events dialog.",
    }),
  };
}
