// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { I18n } from "@lingui/core";
import { ussdMessages } from "./ussd.messages.ts";

/** The text channel pages in navigation order, each with the permission its route checks (router.tsx). */
export function ussdPages(i18n: I18n) {
  const m = ussdMessages(i18n);
  return [
    { path: "", label: m.navCodes, permission: "ussd.view", installationOnly: false },
    { path: "/connections", label: m.navConnections, permission: "ussd.view", installationOnly: false },
    { path: "/settings", label: m.navSettings, permission: "ussd.view", installationOnly: false },
    { path: "/exceptions", label: m.navExceptions, permission: "ussd.view", installationOnly: false },
    { path: "/delegates", label: m.navDelegates, permission: "ussd.view", installationOnly: false },
    { path: "/user-data", label: m.navUserData, permission: "ussd.view", installationOnly: false },
    { path: "/sessions", label: m.navSessions, permission: "ussd.view", installationOnly: false },
    { path: "/push", label: m.navPush, permission: "ussd.view", installationOnly: false },
    { path: "/runtimes", label: m.navRuntimes, permission: "ussd.runtimes.manage", installationOnly: true },
  ] as const;
}
