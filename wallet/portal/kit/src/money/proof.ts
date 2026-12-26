// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** What a part of the proof line may show at this moment. */

export type ProofState = 'proven' | 'running' | 'broken' | 'waiting';

export type ProofPart = {
  key: string;
  label: string;
  /** As the server said. */
  state: ProofState;
  /** When the server last proved this part, as milliseconds and as the text to show. */
  provenAt?: number;
  provenText?: string;
  /** How old the proof may become. */
  interval: number;
  detail?: string;
  /** The amount that does not fit, as exact text. */
  difference?: string;
  onOpen?: () => void;
};

export type Shown = ProofState | 'stale';

/** A proof counts as proven only while the server's time of it is there and younger than its interval. */
export function shownState(part: ProofPart, now: number): Shown {
  if (part.state !== 'proven') return part.state;
  const at = part.provenAt;
  const fresh = at !== undefined && Number.isFinite(at) && at <= now + part.interval && now - at <= part.interval;
  return fresh ? 'proven' : 'stale';
}
