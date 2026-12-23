// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  currentReports,
  type DeviceOverflow,
  type DeviceReports,
  noDeviceReports,
  withDeviceOverflow,
  withSession,
} from "./device-problems.ts";

/** The documents the canvas draws, unsaved edits included, as `usePageChecks` takes them. */
interface LiveDoc {
  readonly path: string;
  readonly kind: string;
  readonly parsed: unknown;
}

/** The plugin's key, from its plugin document; undefined when it has none. */
function pluginKeyOf(documents: readonly LiveDoc[]): string | undefined {
  const plugin = documents.find((d) => d.kind === "plugin")?.parsed;
  const key = typeof plugin === "object" && plugin !== null ? (plugin as { key?: unknown }).key : undefined;
  return typeof key === "string" ? key : undefined;
}

/**
 * A paired device's overflow reports for the canvas's Problems (build log row 423): the device bay hands in each report
 * and the session with its devices' names; each is placed among `live`'s pages as they are when it arrives, and dropped
 * for good once its page's draft changes or the session ends.
 */
export function useDeviceReports(live: readonly LiveDoc[]): {
  readonly reports: DeviceReports;
  readonly names: ReadonlyMap<string, string>;
  readonly onOverflow: (overflow: DeviceOverflow) => void;
  readonly onLink: (link: {
    readonly session: string | undefined;
    readonly names: ReadonlyMap<string, string>;
  }) => void;
} {
  const [state, setState] = useState<DeviceReports>(noDeviceReports);
  const [names, setNames] = useState<ReadonlyMap<string, string>>(() => new Map());
  const pages = useRef(live);
  pages.current = live;
  const onOverflow = useCallback(
    (overflow: DeviceOverflow) =>
      setState((r) => withDeviceOverflow(r, overflow, pages.current, pluginKeyOf(pages.current))),
    [],
  );
  const onLink = useCallback(
    (link: { readonly session: string | undefined; readonly names: ReadonlyMap<string, string> }) => {
      setState((r) => withSession(r, link.session));
      setNames(link.names);
    },
    [],
  );
  // Dropped from the state, not only from what shows: undoing back to the old draft does not bring a report back.
  useEffect(() => setState((r) => currentReports(r, live)), [live]);
  const reports = useMemo(() => currentReports(state, live), [state, live]);
  return { reports, names, onOverflow, onLink };
}
