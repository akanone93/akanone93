// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { Client } from "@connectrpc/connect";
import type { Diagnostic, SimulatedScreen, UssdSimulatorService } from "@plux/api";
import { useCallback, useEffect, useRef, useState } from "react";
import { plxCode } from "../../components/refusal.tsx";

/** The simulator's calls, so that a test can answer them. */
export type SimulatorClient = Pick<
  Client<typeof UssdSimulatorService>,
  "simulateStart" | "simulateStep" | "simulateEnd"
>;

/** What to play and for whom. */
export interface Call {
  readonly appId: string;
  readonly environmentId: string;
  readonly profile: string;
  readonly locale: string;
  readonly dial: string;
}

/** What the phone shows: nothing yet, the errors of a draft that does not compile, or a screen, `step` counting them. */
export type Phase =
  | { readonly kind: "idle" }
  | { readonly kind: "invalid"; readonly diagnostics: readonly Diagnostic[] }
  | { readonly kind: "screen"; readonly screen: SimulatedScreen; readonly step: number };

/** Hangs up. The server ends a session by itself when nobody replies, so a failure needs no answer. */
function end(client: SimulatorClient, sessionId: string): void {
  if (sessionId !== "") {
    client.simulateEnd({ sessionId }).catch(() => undefined);
  }
}

/** The code of a reply to a session that is over or was never begun. */
const SESSION_OVER = "PLX-4500";

/**
 * One simulated session (STU-135). The server keeps it; this holds its last screen only and never what was typed. An
 * answer that arrives after a newer call is dropped, and leaving the panel hangs up.
 */
export function useSimulator(client: SimulatorClient) {
  const [phase, setPhase] = useState<Phase>({ kind: "idle" });
  const [error, setError] = useState<unknown>(null);
  const [expired, setExpired] = useState(false);
  const [busy, setBusy] = useState(false);
  const session = useRef("");
  const turn = useRef(0);
  const steps = useRef(0);

  const run = useCallback(async (call: (current: () => boolean) => Promise<Phase>) => {
    const mine = ++turn.current;
    setBusy(true);
    setError(null);
    setExpired(false);
    try {
      const next = await call(() => mine === turn.current);
      if (mine === turn.current) {
        setPhase(next);
      }
    } catch (e) {
      if (mine !== turn.current) {
        return;
      }
      if (plxCode(e) === SESSION_OVER) {
        session.current = "";
        setPhase({ kind: "idle" });
        setExpired(true);
      } else {
        setError(e);
      }
    } finally {
      if (mine === turn.current) {
        setBusy(false);
      }
    }
  }, []);

  const shown = useCallback((screen: SimulatedScreen | undefined): Phase => {
    steps.current += 1;
    return screen === undefined ? { kind: "idle" } : { kind: "screen", screen, step: steps.current };
  }, []);

  const start = useCallback(
    (call: Call) =>
      run(async (current) => {
        const res = await client.simulateStart({ ...call, releaseSequence: 0n });
        if (!current()) {
          end(client, res.sessionId);
          return { kind: "idle" };
        }
        session.current = res.sessionId;
        return res.diagnostics.length > 0 ? { kind: "invalid", diagnostics: res.diagnostics } : shown(res.screen);
      }),
    [client, run, shown],
  );

  const reply = useCallback(
    (text: string) =>
      run(async () => shown((await client.simulateStep({ sessionId: session.current, reply: text })).screen)),
    [client, run, shown],
  );

  const hangUp = useCallback(() => {
    const id = session.current;
    session.current = "";
    turn.current += 1;
    setBusy(false);
    setPhase({ kind: "idle" });
    end(client, id);
  }, [client]);

  useEffect(() => hangUp, [hangUp]);

  return { phase, error, expired, busy, start, reply, hangUp };
}
