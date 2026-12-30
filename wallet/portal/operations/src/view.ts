// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The customer view of one tab: one customer, one reason, and nothing after its end. */

export type View = { viewId: string; partyId: string; reason: string; openedAt: string; expiresAt: string };

export class Views {
  private view: View | null = null;
  private data = new Map<string, unknown>();

  open(view: View): void {
    this.close();
    this.view = view;
  }

  /** Also at the end of a session: the page is emptied. */
  close(): void {
    this.view = null;
    this.data.clear();
  }

  /** The view for this customer, or null when a reason has to be given first. */
  of(partyId: string, now: number): View | null {
    if (this.view && Date.parse(this.view.expiresAt) <= now) this.close();
    return this.view?.partyId === partyId ? this.view : null;
  }

  keep(partyId: string, name: string, value: unknown, now: number): void {
    if (this.of(partyId, now)) this.data.set(name, value);
  }

  read(partyId: string, name: string, now: number): unknown {
    return this.of(partyId, now) ? this.data.get(name) : undefined;
  }
}

/** Seconds left, shown from two minutes before the end. */
export function timeLeft(view: View, now: number): number | null {
  const left = Math.ceil((Date.parse(view.expiresAt) - now) / 1000);
  return left <= 120 ? Math.max(left, 0) : null;
}

export const customerSees = (view: View): string =>
  `The customer will see: support, ${view.openedAt.slice(0, 16).replace('T', ' ')}, reason: ${view.reason}`;

/**
 * What survives the end of a session, in memory only: the address with its filter codes, for the same
 * person. No value, reason, form or view is part of it.
 */
export class Resume {
  private last: { person: string; address: string } | null = null;

  leave(person: string, address: string): void {
    this.last = { person, address };
  }

  back(person: string): string {
    const found = this.last?.person === person ? this.last.address : '/';
    this.last = null;
    return found;
  }
}
