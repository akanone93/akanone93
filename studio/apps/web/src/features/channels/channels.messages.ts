// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { I18n } from "@lingui/core";

/** Strings of the USSD channel's settings and of the blocked report. */
export function channelMessages(i18n: I18n) {
  return {
    sensitiveRefused: i18n._({
      id: "channels.sensitiveRefused",
      message: "A sensitive value cannot be sent by SMS.",
      comment: "Refusal of an SMS parameter",
    }),
    section: i18n._({ id: "channels.section", message: "USSD", comment: "Title of the channel section" }),
    classNative: i18n._({ id: "channels.classNative", message: "Runs as it is", comment: "USSD class" }),
    classMapped: i18n._({ id: "channels.classMapped", message: "Adapted", comment: "USSD class" }),
    classSilent: i18n._({ id: "channels.classSilent", message: "Left out, children kept", comment: "USSD class" }),
    classBlocked: i18n._({ id: "channels.classBlocked", message: "Needs an alternative", comment: "USSD class" }),
    shownAs: (mapping: string) =>
      i18n._({
        id: "channels.shownAs",
        message: "Shown as: {mapping}",
        comment: "What an element becomes on USSD",
        values: { mapping },
      }),
    hide: i18n._({ id: "channels.hide", message: "Hide on USSD", comment: "Switch" }),
    label: i18n._({ id: "channels.label", message: "Short label", comment: "Field" }),
    text: i18n._({ id: "channels.text", message: "Text shown instead", comment: "Field" }),
    bound: i18n._({
      id: "channels.bound",
      message: "Set by a translation or expression; edit it in the JSON editor.",
      comment: "Note",
    }),
    budgetGsm: (used: number, limit: number) =>
      i18n._({
        id: "channels.budgetGsm",
        message: "{used} of {limit} characters",
        comment: "Label budget",
        values: { used, limit },
      }),
    budgetUcs: (used: number, limit: number) =>
      i18n._({
        id: "channels.budgetUcs",
        message: "{used} of {limit} characters (UCS-2)",
        comment: "Label budget",
        values: { used, limit },
      }),
    removeAlternative: i18n._({
      id: "channels.removeAlternative",
      message: "Remove USSD alternative",
      comment: "Button",
    }),
    hasAlternative: i18n._({
      id: "channels.hasAlternative",
      message: "Replaced on USSD by an alternative.",
      comment: "Note",
    }),
    enabled: i18n._({ id: "channels.enabled", message: "Offer on USSD", comment: "Switch" }),
    pluginLabel: i18n._({ id: "channels.pluginLabel", message: "Menu entry", comment: "Field" }),
    pages: i18n._({ id: "channels.pages", message: "Pages", comment: "Heading" }),
    excludePage: (page: string) =>
      i18n._({ id: "channels.excludePage", message: "Leave {page} out", comment: "Switch", values: { page } }),
    onlyPage: (page: string) =>
      i18n._({ id: "channels.onlyPage", message: "Show {page} on USSD only", comment: "Switch", values: { page } }),
    templates: i18n._({ id: "channels.templates", message: "SMS templates", comment: "Heading" }),
    templateText: (key: string) =>
      i18n._({ id: "channels.templateText", message: "Text of {key}", comment: "Field", values: { key } }),
    segments: (segments: number, length: number) =>
      i18n._({
        id: "channels.segments",
        message: "{segments} SMS, {length} characters",
        comment: "Segment counter",
        values: { segments, length },
      }),
    segmentsIn: (locale: string, segments: number, length: number) =>
      i18n._({
        id: "channels.segmentsIn",
        message: "{locale}: {segments} SMS, {length} characters",
        comment: "Segment counter of a language",
        values: { locale, segments, length },
      }),
    appTitle: i18n._({ id: "channels.appTitle", message: "USSD channel", comment: "Card title" }),
    appCaption: i18n._({
      id: "channels.appCaption",
      message: "Whether the app can be used by short code, and how.",
      comment: "Card caption",
    }),
    appOn: i18n._({ id: "channels.appOn", message: "Use the app over USSD", comment: "Switch" }),
    ussdOnly: i18n._({ id: "channels.ussdOnly", message: "USSD only (no Flutter app)", comment: "Switch" }),
    menuTitle: i18n._({ id: "channels.menuTitle", message: "Home menu title", comment: "Field" }),
    userData: i18n._({ id: "channels.userData", message: "User-data store", comment: "Field" }),
    userDataNone: i18n._({ id: "channels.userDataNone", message: "Not chosen", comment: "Choice" }),
    userDataPlux: i18n._({ id: "channels.userDataPlux", message: "Hosted by Plux", comment: "Choice" }),
    userDataInstitution: i18n._({
      id: "channels.userDataInstitution",
      message: "Held by your institution",
      comment: "Choice",
    }),
    userDataNote: i18n._({
      id: "channels.userDataNote",
      message: "Changing the store moves no data.",
      comment: "Warning",
    }),
    slowCall: i18n._({ id: "channels.slowCall", message: "When a call takes too long", comment: "Field" }),
    slowEnd: i18n._({ id: "channels.slowEnd", message: "End the session", comment: "Choice" }),
    slowSms: i18n._({ id: "channels.slowSms", message: "Send the result by SMS", comment: "Choice" }),
    consent: i18n._({ id: "channels.consent", message: "Ask for telemetry consent", comment: "Switch" }),
    handoff: i18n._({ id: "channels.handoff", message: "Offer to continue over USSD without data", comment: "Switch" }),
    appLink: i18n._({ id: "channels.appLink", message: "App link sent by SMS", comment: "Field" }),
    homeMenu: i18n._({ id: "channels.homeMenu", message: "Home menu", comment: "Heading" }),
    menuDefault: i18n._({ id: "channels.menuDefault", message: "Every enabled plugin is listed.", comment: "Note" }),
    menuAdd: (plugin: string) =>
      i18n._({ id: "channels.menuAdd", message: "Add {plugin}", comment: "Button", values: { plugin } }),
    menuHide: (entry: string) =>
      i18n._({ id: "channels.menuHide", message: "Hide {entry}", comment: "Switch", values: { entry } }),
    menuUp: (entry: string) =>
      i18n._({ id: "channels.menuUp", message: "Move {entry} up", comment: "Button", values: { entry } }),
    menuRemove: (entry: string) =>
      i18n._({ id: "channels.menuRemove", message: "Remove {entry}", comment: "Button", values: { entry } }),
    readOnly: i18n._({ id: "channels.readOnly", message: "You cannot edit this now.", comment: "Note" }),
    template: i18n._({ id: "channels.template", message: "Template", comment: "Field of sendSms" }),
    noTemplates: i18n._({
      id: "channels.noTemplates",
      message: "This plugin declares no SMS template.",
      comment: "Note",
    }),
    messaging: i18n._({ id: "channels.messaging", message: "Messaging", comment: "Palette group" }),
    addSms: (port: string) =>
      i18n._({ id: "channels.addSms", message: "Add SMS after {port}", comment: "Quick add button", values: { port } }),
    hideFix: i18n._({ id: "channels.hideFix", message: "Hide on USSD", comment: "Button under a finding" }),
    alternativeFix: i18n._({
      id: "channels.alternativeFix",
      message: "Add USSD alternative",
      comment: "Button under a finding",
    }),
    alternativeText: i18n._({
      id: "channels.alternativeText",
      message: "Available in the app",
      comment: "The text a new USSD alternative shows",
    }),
    filter: i18n._({ id: "channels.filter", message: "Channel", comment: "Filter of the Problems list" }),
    filterAll: i18n._({ id: "channels.filterAll", message: "All", comment: "Problems filter: every finding" }),
    filterUssd: i18n._({ id: "channels.filterUssd", message: "USSD", comment: "Problems filter: USSD findings" }),
    reachedBy: (flow: string) =>
      i18n._({
        id: "channels.reachedBy",
        message: "Reached by {flow}",
        values: { flow },
        comment: "Heading of blocked elements of one flow",
      }),
    otherFindings: i18n._({
      id: "channels.otherFindings",
      message: "Other USSD findings",
      comment: "Heading of channel findings that name no flow",
    }),
  };
}
export type ChannelMessages = ReturnType<typeof channelMessages>;
