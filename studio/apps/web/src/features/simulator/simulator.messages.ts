// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { I18n } from "@lingui/core";

/** Messages of the USSD simulator beside the plugin canvas (STU-135). */
export function simulatorMessages(i18n: I18n) {
  return {
    title: i18n._({
      id: "simulator.title",
      message: "USSD simulator",
      comment: "Name of the panel that plays the app as a USSD session, and of the command that opens it.",
    }),
    caption: i18n._({
      id: "simulator.caption",
      message: "Plays the saved draft with its mock data. No API is called, and every PIN is accepted.",
      comment: "Under the title of the USSD simulator.",
    }),
    close: i18n._({ id: "simulator.close", message: "Close the simulator", comment: "Button." }),
    environment: i18n._({
      id: "simulator.environment",
      message: "Environment",
      comment: "Which environment's variables the simulated session reads.",
    }),
    profile: i18n._({
      id: "simulator.profile",
      message: "Operator",
      comment: "The operator profile whose screen limits apply.",
    }),
    defaultProfile: i18n._({
      id: "simulator.defaultProfile",
      message: "Standard limits",
      comment: "Choice of the operator profile: no particular operator.",
    }),
    language: i18n._({
      id: "simulator.language",
      message: "Language",
      comment: "The language of the simulated person.",
    }),
    languageUnset: i18n._({
      id: "simulator.languageUnset",
      message: "Not chosen yet",
      comment: "Choice of the simulated person's language: the app asks, or uses its default.",
    }),
    dial: i18n._({
      id: "simulator.dial",
      message: "Number to dial",
      comment: "Field for a USSD code such as *847#.",
    }),
    dialHint: i18n._({
      id: "simulator.dialHint",
      message: "Digits after the code choose from the first screens: *847*1*2#.",
      comment: "Under the field for the USSD code.",
    }),
    call: i18n._({ id: "simulator.call", message: "Dial", comment: "Button that starts the simulated session." }),
    screen: i18n._({
      id: "simulator.screen",
      message: "Phone screen",
      comment: "Accessible name of the simulated phone's display.",
    }),
    idle: i18n._({
      id: "simulator.idle",
      message: "Dial a code to start.",
      comment: "On the simulated phone before a session.",
    }),
    reply: i18n._({
      id: "simulator.reply",
      message: "Reply",
      comment: "Field for what the person types on the phone.",
    }),
    send: i18n._({ id: "simulator.send", message: "Send", comment: "Button that sends the reply." }),
    back: i18n._({ id: "simulator.back", message: "Back", comment: "Button: to the screen before." }),
    home: i18n._({ id: "simulator.home", message: "Main menu", comment: "Button: to the app's first screen." }),
    restart: i18n._({ id: "simulator.restart", message: "Restart", comment: "Button: dials the same code again." }),
    hangUp: i18n._({ id: "simulator.hangUp", message: "Hang up", comment: "Button that ends the session." }),
    ended: i18n._({
      id: "simulator.ended",
      message: "The session ended.",
      comment: "After the last screen of a simulated session.",
    }),
    expired: i18n._({
      id: "simulator.expired",
      message: "The session is over. Dial again.",
      comment: "A reply came after the simulated session had timed out.",
    }),
    failed: i18n._({
      id: "simulator.failed",
      message: "The simulator did not answer.",
      comment: "A call to the simulator failed; the server's reason follows.",
    }),
    invalid: i18n._({
      id: "simulator.invalid",
      message: "The draft has errors, so it cannot be played.",
      comment: "Heading above the errors of a draft that does not compile.",
    }),
    visible: i18n._({
      id: "simulator.visible",
      message: "USSD cannot hide what is typed. Anyone who sees the screen can read this PIN.",
      comment: "Notice on every step that asks for a PIN or another secret (USSD-039).",
    }),
    budget: i18n._({
      id: "simulator.budget",
      message: "Characters on this screen",
      comment: "Accessible name of the meter of the characters a USSD screen uses.",
    }),
    used: (used: number, allowed: number, encoding: string) =>
      i18n._({
        id: "simulator.used",
        message: "{used} of {allowed} characters, {encoding}",
        values: { used, allowed, encoding },
        comment: "Beside the meter; encoding is GSM 7-bit or Unicode.",
      }),
    over: (over: number) =>
      i18n._({
        id: "simulator.over",
        message: "{over, plural, one {# character too many} other {# characters too many}}",
        values: { over },
        comment: "The USSD screen is longer than the operator allows.",
      }),
    gsm: i18n._({ id: "simulator.gsm", message: "GSM 7-bit", comment: "A text encoding of USSD." }),
    unicode: i18n._({ id: "simulator.unicode", message: "Unicode", comment: "A text encoding of USSD (UCS-2)." }),
    part: (part: number) =>
      i18n._({
        id: "simulator.part",
        message: "Part {part} of a screen that is too long for one",
        values: { part },
        comment: "The screen was split because the operator allows fewer characters.",
      }),
    page: (page: string) =>
      i18n._({
        id: "simulator.page",
        message: "Page: {page}",
        values: { page },
        comment: "Which page of the app the simulated phone shows, as plugin/page.",
      }),
    leftOut: i18n._({
      id: "simulator.leftOut",
      message: "Not shown on USSD",
      comment: "Heading above the elements of the page that the channel leaves out.",
    }),
    reasons: {
      hidden: i18n._({
        id: "simulator.reasonHidden",
        message: "hidden on USSD",
        comment: "Why an element is missing.",
      }),
      replaced: i18n._({
        id: "simulator.reasonReplaced",
        message: "its alternative is shown",
        comment: "Why an element is missing.",
      }),
      blocked: i18n._({
        id: "simulator.reasonBlocked",
        message: "USSD cannot run it",
        comment: "Why an element is missing.",
      }),
      silent: i18n._({
        id: "simulator.reasonSilent",
        message: "it has nothing to say as text",
        comment: "Why an element, such as an icon, is missing.",
      }),
    } as Readonly<Record<string, string>>,
    component: i18n._({ id: "simulator.component", message: "Component", comment: "An element that is a component." }),
    show: (element: string) =>
      i18n._({
        id: "simulator.show",
        message: "Show {element} on the canvas",
        values: { element },
        comment: "Accessible name of the button that selects a left-out element on the canvas.",
      }),
    problems: i18n._({
      id: "simulator.problems",
      message: "Problems in this step",
      comment: "Heading above the error codes of a step.",
    }),
    traces: i18n._({
      id: "simulator.traces",
      message: "Actions of this step",
      comment: "Heading above the actions that ran; opens on demand.",
    }),
  };
}

export type SimulatorMessages = ReturnType<typeof simulatorMessages>;
