// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The described lists as the operations portal draws them. */
import { ListView as KitList, type Lists } from '@wallet/portal-kit/pages/ListView';
import type { ComponentProps } from 'react';
import { addressOf, addressOfRecord } from './guard';
import { blockOf, filtersOf, fromAddress, toAddress } from './lists';

const LISTS: Lists = {
  addressOf,
  addressOfRecord,
  blockOf,
  filtersOf,
  fromAddress,
  toAddress,
  exports: { right: 'wallet.ops.export', to: '/exports' },
};

export const ListView = (props: Omit<ComponentProps<typeof KitList>, 'lists'>) => <KitList lists={LISTS} {...props} />;
