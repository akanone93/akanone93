// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Which page an address is (business-portal.md §5.8). An address carries at most a code. */
import { el } from '@wallet/portal-kit/public';
import type { Call } from './call';
import { info } from './info';
import { invoice } from './invoice';
import { openInApp } from './open';
import { pay } from './pay';
import { keep, stop } from './stop';
import { verify } from './verify';

/** What a view draws into, and its way to the server. */
export type View = (root: HTMLElement, call: Call, code: string) => void;

/** The cards whose page stands here; BP-92 has no interface description and only refuses. */
export const PUBLIC_PAGES = ['BP-90', 'BP-91', 'BP-93', 'BP-94', 'BP-95'];

const CODE = /^[\w-]{4,128}$/;

const ROUTES: readonly (readonly [RegExp, View])[] = [
  [/^\/verify$/, verify],
  [/^\/verify\/([^/]+)$/, verify],
  [/^\/i\/([^/]+)$/, invoice],
  [/^\/pay\/([^/]+)$/, pay],
  [/^\/open\/[a-z-]{1,20}\/([^/]+)$/, openInApp],
  [/^\/stop$/, stop],
  [/^\/stop\/keep\/([^/]+)$/, keep],
  [/^\/info(?:\/fees)?$/, info],
  [/^\/info\/help\/([^/]+)$/, info],
];

/** The view of a path and its code; a code of another shape is no code. */
export function match(path: string): { view: View; code: string } | null {
  for (const [shape, view] of ROUTES) {
    const found = shape.exec(path);
    if (found) return { view, code: CODE.test(found[1] ?? '') ? (found[1] ?? '') : '' };
  }
  return null;
}

export function route(path: string, root: HTMLElement, call: Call): void {
  const found = match(path);
  if (found) found.view(root, call, found.code);
  else root.replaceChildren(el('h1', 'This address leads to no page.'));
}
