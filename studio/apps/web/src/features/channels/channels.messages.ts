// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { I18n } from "@lingui/core";

/** Strings of the USSD channel's settings and of the blocked report. */
export function channelMessages(i18n: I18n) {
  return {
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
