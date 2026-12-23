// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { I18n } from "@lingui/core";
import { ussdMessages } from "./ussd.messages.ts";

/** The text channel pages in navigation order, each with the permission its route checks (router.tsx). */
export function ussdPages(i18n: I18n) {
  const m = ussdMessages(i18n);
  return [{ path: "", label: m.navCodes, permission: "ussd.view", installationOnly: false }] as const;
}
