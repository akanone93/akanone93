// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { lazy, memo, type ReactElement, Suspense, useCallback, useMemo, useState } from "react";
import { type Command, useScopedCommands } from "../../lib/commands/index.ts";
import type { NodeAction } from "./screen-facts.tsx";
import { simulatorMessages } from "./simulator.messages.ts";

/** The panel and its styles load when the simulator first opens, never with the canvas (STU-122). */
const OpenSimulator = lazy(() => import("./open-simulator.tsx"));

export interface SimulatorHostProps {
  readonly appId: string | undefined;
  /** The app's languages. */
  readonly locales: readonly string[];
  /** Selects a node on the canvas; undefined when it is not on it. */
  readonly nodeAction: NodeAction;
}

/** The simulator of the plugin canvas and the command that opens it (STU-135). */
export const SimulatorHost = memo(function SimulatorHost(props: SimulatorHostProps): ReactElement | null {
  const m = simulatorMessages(useLingui().i18n);
  const [open, setOpen] = useState(false);
  const list = useMemo<readonly Command[]>(
    () => [
      {
        id: "ussd.simulate",
        title: m.title,
        group: "navigate",
        permission: "ussd.simulate",
        run: () => setOpen((was) => !was),
      },
    ],
    [m.title],
  );
  useScopedCommands("simulator", list);
  const close = useCallback(() => setOpen(false), []);
  if (!open || props.appId === undefined) {
    return null;
  }
  return (
    <Suspense fallback={null}>
      <OpenSimulator {...props} appId={props.appId} onClose={close} />
    </Suspense>
  );
});
