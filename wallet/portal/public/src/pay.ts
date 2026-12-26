// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { el } from '@wallet/portal-kit/public';
import type { View } from './route';

/** BP-92: the operation behind it has no interface description, so every code is refused alike. */
export const pay: View = (root) => {
  root.replaceChildren(el('h1', 'Pay a shop'), el('p', 'This payment cannot be shown here. Go back to the shop.'));
};
