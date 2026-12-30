// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** One intention of a person, sent once: repeated only after a lost answer and with the same key. */
import type { Record_ } from '../engine/wire';

/** What the server said at the end. `text` is shown; the code stands small at its end. */
export type Answer = { ok: true; text: string; value?: Record_ } | { ok: false; text: string; code?: string };

export type Progress =
  | { step: 'ready' }
  | { step: 'sending' }
  | { step: 'unknown' }
  | { step: 'answered'; answer: Answer };

/** Sends one request with its `Idempotency-Key`. It fails, by any error, when no answer came. */
export type Send<T> = (body: T, key: string, signal: AbortSignal) => Promise<Answer>;

/** Waiting times in milliseconds: for one answer, and before each repeat; the last one stays. */
export type Pace = { patience: number; pauses: readonly number[] };
export const PACE: Pace = { patience: 10_000, pauses: [1_000, 2_000, 5_000, 10_000, 30_000] };

/**
 * Holds one request until the server has answered. While it is under way or its answer is not known,
 * another start does nothing, so no second request with another key can leave.
 */
export class Once<T> {
  private progress: Progress = { step: 'ready' };
  private readonly listeners = new Set<() => void>();
  private wake: (() => void) | undefined;

  constructor(
    private readonly send: () => Send<T>,
    private readonly pace: Pace = PACE,
  ) {}

  readonly subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  readonly now = (): Progress => this.progress;

  private go(progress: Progress): void {
    this.progress = progress;
    for (const listener of this.listeners) listener();
  }

  /** Whether an answer is still missing. Nothing else about this matter may be sent meanwhile. */
  get open(): boolean {
    return this.progress.step === 'sending' || this.progress.step === 'unknown';
  }

  /** Forgets an answer that has been read. It does nothing while an answer is missing. */
  readonly clear = (): void => {
    if (!this.open) this.go({ step: 'ready' });
  };

  /** Repeats now instead of after the pause, for example when the connection is back. */
  readonly hurry = (): void => this.wake?.();

  /** Sends the body and repeats the same request until there is an answer. */
  async start(body: T): Promise<Answer | null> {
    if (this.open) return null;
    const key = crypto.randomUUID();
    this.go({ step: 'sending' });
    for (let round = 0; ; round += 1) {
      const answer = await this.attempt(body, key);
      if (answer) {
        this.go({ step: 'answered', answer });
        return answer;
      }
      if (this.progress.step !== 'unknown') this.go({ step: 'unknown' });
      await this.pause(this.pace.pauses[Math.min(round, this.pace.pauses.length - 1)] ?? 0);
    }
  }

  private async attempt(body: T, key: string): Promise<Answer | null> {
    const stop = new AbortController();
    let timer: ReturnType<typeof setTimeout> | undefined;
    const late = new Promise<null>((resolve) => {
      timer = setTimeout(() => resolve(null), this.pace.patience);
    });
    try {
      return await Promise.race([this.send()(body, key, stop.signal), late]);
    } catch {
      return null;
    } finally {
      clearTimeout(timer);
      stop.abort();
    }
  }

  private pause(length: number): Promise<void> {
    return new Promise((resolve) => {
      const timer = setTimeout(resolve, length);
      this.wake = () => {
        clearTimeout(timer);
        resolve();
      };
    });
  }
}
