// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { createContext, type ReactNode, useContext, useEffect } from 'react';
import { en } from '../messages/en';
import { Tag, type TagColor } from '../ui/primitives';
import { type Entity, states } from './states';

/** What the application does with a state that has no word, for example sending it to telemetry. */
export type UnknownState = (entity: string, code: string) => void;

const Report = createContext<UnknownState>(() => {});

/** Hands every state without a word to the application. */
export function StateReports({ onUnknown, children }: { onUnknown: UnknownState; children: ReactNode }) {
  return <Report.Provider value={onUnknown}>{children}</Report.Provider>;
}

/** The word and colour of a state; null for an entity or code that has no entry. */
export function stateWord(entity: string, code: string): { label: string; color: TagColor } | null {
  let map: ReturnType<typeof states>;
  try {
    map = states(entity as Entity);
  } catch {
    return null;
  }
  return Object.hasOwn(map, code) ? (map[code] ?? null) : null;
}

/** One state as its word and colour. A state without an entry is "Not known" in gray and is reported. */
export function StateTag({ entity, state }: { entity: Entity; state: string }) {
  const found = stateWord(entity, state);
  const report = useContext(Report);
  useEffect(() => {
    if (!found) report(entity, state);
  }, [found, report, entity, state]);
  return <Tag color={found?.color ?? 'gray'}>{found?.label ?? en.signs.notKnown}</Tag>;
}
