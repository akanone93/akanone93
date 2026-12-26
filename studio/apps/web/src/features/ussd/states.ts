// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { ShortCodeProof, ShortCodeState } from "@plux/api";
import type { StatusKind } from "@plux/ui";
import type { ussdMessages } from "./ussd.messages.ts";

type Messages = ReturnType<typeof ussdMessages>;

/** How far a short code has come, in words and in the colour of its pill. */
export function codeState(m: Messages, state: ShortCodeState): { status: StatusKind; label: string } {
  switch (state) {
    case ShortCodeState.ACTIVE:
      return { status: "success", label: m.stateActive };
    case ShortCodeState.PROVEN:
      return { status: "warning", label: m.stateProven };
    case ShortCodeState.REFUSED:
      return { status: "danger", label: m.stateRefused };
    default:
      return { status: "neutral", label: m.stateUnproven };
  }
}

export function proofName(m: Messages, proof: ShortCodeProof): string {
  switch (proof) {
    case ShortCodeProof.DIAL:
      return m.proofDial;
    case ShortCodeProof.OPERATOR:
      return m.proofOperator;
    default:
      return m.proofNone;
  }
}
