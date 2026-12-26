// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { Link, useParams } from "@tanstack/react-router";
import type { ReactElement } from "react";
import { refusalMessages } from "./refusal.messages.ts";

/** The way to the requests of the page's app, beside the text that says a change waits for approval (STU-102). */
export function ApprovalsLink(): ReactElement {
  const m = refusalMessages(useLingui().i18n);
  const { org = "", app } = useParams({ strict: false }) as { org?: string; app?: string };
  return (
    <Link to="/o/$org/approvals" params={{ org }} search={{ app }} className="underline">
      {m.approvalsLink}
    </Link>
  );
}
