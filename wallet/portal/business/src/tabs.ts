// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * The other tabs of this browser (PRT-512): whoever changes the organisation or ends the session says
 * so, and every tab that acts for another one stops. Nothing is stored; a message carries a name only.
 */

export type Said = { organisation: string; name: string } | { ended: true };

/** What a tab does on a message, when it acts for `mine`. `null` when nothing concerns it. */
export function heard(
  message: unknown,
  mine: string | null,
): { kind: 'ended' } | { kind: 'other'; name: string } | null {
  if (mine === null || typeof message !== 'object' || message === null) return null;
  const { ended, organisation, name } = message as Record<string, unknown>;
  if (ended === true) return { kind: 'ended' };
  if (typeof organisation !== 'string' || organisation === mine) return null;
  return { kind: 'other', name: typeof name === 'string' ? name.slice(0, 200) : 'another company' };
}

export type Channel = {
  say: (said: Said) => void;
  listen: (on: (message: unknown) => void) => () => void;
};

export function browserChannel(): Channel {
  const channel = new BroadcastChannel('wallet-business');
  return {
    say: (said) => channel.postMessage(said),
    listen: (on) => {
      const heard = (event: MessageEvent) => on(event.data);
      channel.addEventListener('message', heard);
      return () => channel.removeEventListener('message', heard);
    },
  };
}
