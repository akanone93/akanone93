// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * The course of one question to the phone (business-portal.md §2.3). It holds no page and no call of its
 * own: the caller gives the operations. It sends a confirmed request once, with one key, and never on
 * its own after a gap, a change of content or a change of the session.
 */
import type { PhoneState } from './PhoneSheet';

/** The content as the module wrote it, and the end of the question. */
export type Written = {
  id: string;
  digest: string;
  amount: string;
  receiver: string;
  account: string;
  until: number;
};

/** What the module answered to the request itself. Only `done` carries words such as "Paid". */
export type Sent = { kind: 'done'; words: string } | { kind: 'refused'; text: string } | { kind: 'unknown' };

export type Ports = {
  prepare: () => Promise<Written | null>;
  /** The state of the question and the digest of what it is about now; null where no answer came. */
  look: (id: string) => Promise<{ state: PhoneState; digest: string } | null>;
  cancel: (id: string) => Promise<void>;
  send: (id: string, key: string) => Promise<Sent>;
  /** False as soon as the session has ended or the browser acts for another organisation. */
  current: () => boolean;
  newKey: () => string;
  now: () => number;
};

export type Note = 'changed' | 'not-sent' | 'help' | 'busy' | 'no-question' | null;

export type View = {
  written: Written | null;
  state: PhoneState;
  /** The answer of the module; null while it is not known. */
  answer: string | null;
  note: Note;
};

/** A longer silence than this and the page no longer counts as open when the yes arrives (PRT-525). */
export const GAP = 30_000;
/** After so many expired questions in a row the help is offered instead of a new one (PRT-523). */
export const EXPIRED_MOST = 3;

const ENDED: ReadonlySet<PhoneState> = new Set(['used', 'refused', 'cancelled', 'expired']);
const IDLE: View = { written: null, state: 'cancelled', answer: null, note: null };

/** One for each session: it never holds two open questions (PRT-521). */
export class Desk {
  view: View = IDLE;
  private ports: Ports | null = null;
  private key = '';
  private seen = 0;
  private expired = 0;
  private sending = false;
  /** Grows with each question and each close, so that a late answer changes nothing. */
  private round = 0;

  constructor(private readonly changed: (view: View) => void) {}

  get open(): boolean {
    return this.ports !== null;
  }

  private show(part: Partial<View>): void {
    this.view = { ...this.view, ...part };
    this.changed(this.view);
  }

  /** Asks the module for a new question; only a press of the person leads here. */
  async ask(ports: Ports): Promise<void> {
    // A request whose answer is not known keeps the desk, so that its key is not lost.
    const unknown = this.view.state === 'used' && this.key !== '';
    if (this.ports && (unknown || !ENDED.has(this.view.state))) return this.show({ note: 'busy' });
    if (this.sending || !ports.current()) return;
    if (this.expired >= EXPIRED_MOST) return this.show({ note: 'help' });
    this.ports = ports;
    this.key = ports.newKey();
    const mine = ++this.round;
    this.show({ ...IDLE, state: 'open' });
    const written = await ports.prepare().catch(() => null);
    if (mine !== this.round) {
      if (written) await ports.cancel(written.id);
      return;
    }
    if (!written) {
      this.ports = null;
      return this.show({ state: 'cancelled', note: 'no-question' });
    }
    this.seen = ports.now();
    this.show({ written });
  }

  /** One look at the question. The yes leads to the request, once. */
  async poll(): Promise<void> {
    const { ports, round } = this;
    const written = this.view.written;
    if (!ports || !written || this.sending || ENDED.has(this.view.state)) return;
    if (!ports.current()) return this.withdraw(null);
    const found = await ports.look(written.id).catch(() => null);
    if (!found || round !== this.round || this.sending || ENDED.has(this.view.state)) return;
    const gap = ports.now() - this.seen;
    this.seen = ports.now();
    if (found.digest !== written.digest) return this.withdraw('changed');
    if (found.state === 'granted') {
      if (gap > GAP || ports.now() > written.until) return this.end('cancelled', 'not-sent');
      this.show({ state: 'granted' });
      return this.send();
    }
    if (found.state === 'expired') {
      this.expired += 1;
      return this.end('expired', this.expired >= EXPIRED_MOST ? 'help' : null);
    }
    if (found.state === 'used') return this.end('used', null);
    if (ENDED.has(found.state)) this.expired = 0;
    this.show({ state: found.state });
  }

  /** Repeats a request whose answer is not known, with the same key (PRT-526). */
  async again(): Promise<void> {
    if (this.view.state !== 'used' || this.view.answer !== null || this.key === '') return;
    await this.send();
  }

  private async send(): Promise<void> {
    const { ports, round, key } = this;
    const id = this.view.written?.id;
    if (!ports || id === undefined || this.sending) return;
    if (!ports.current()) return this.end('cancelled', 'not-sent');
    this.sending = true;
    const sent = await ports.send(id, key).catch((): Sent => ({ kind: 'unknown' }));
    this.sending = false;
    if (round !== this.round) return;
    this.expired = 0;
    if (sent.kind === 'unknown') return this.show({ state: 'used', answer: null });
    this.key = '';
    this.show({ state: 'used', answer: sent.kind === 'done' ? sent.words : sent.text });
  }

  private end(state: PhoneState, note: Note): void {
    this.key = '';
    this.show({ state, note });
  }

  private async withdraw(note: Note): Promise<void> {
    const { ports } = this;
    const id = this.view.written?.id;
    this.round += 1;
    this.end('cancelled', note);
    if (ports && id !== undefined) await ports.cancel(id).catch(() => undefined);
  }

  /** "Cancel", or closing the sheet. While the request is under way nothing is withdrawn. */
  async cancel(): Promise<void> {
    if (this.sending || this.view.state === 'granted' || ENDED.has(this.view.state)) return;
    this.expired = 0;
    await this.withdraw(null);
  }

  /** The session ends or the organisation changes: the question goes, and nothing is sent after it. */
  async drop(): Promise<void> {
    const waiting = !ENDED.has(this.view.state) && this.view.state !== 'granted';
    const { ports } = this;
    const id = this.view.written?.id;
    this.round += 1;
    this.ports = null;
    this.key = '';
    this.expired = 0;
    this.show(IDLE);
    if (waiting && ports && id !== undefined) await ports.cancel(id).catch(() => undefined);
  }
}
