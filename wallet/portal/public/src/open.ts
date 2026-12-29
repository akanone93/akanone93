// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { el } from '@wallet/portal-kit/public';
import type { View } from './route';

/** BP-93: says nothing of the code and does not ask the server whether it exists. */
export const openInApp: View = (root) => {
  root.replaceChildren(
    el('h1', 'This opens in the app of your institution'),
    el('p', 'Open this address on the phone that has the app, and sign in there.'),
  );
};
