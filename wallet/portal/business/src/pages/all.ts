// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Every described page of the business portal. BP-01, BP-02 and BP-11 have screens of their own. */
import { COMPANY } from './company';
import { INCOME } from './income';
import { MONEY_PAGES } from './money';
import { OWN } from './own';
import { PARTNER } from './partner';
import { PAYMENTS } from './payments';
import { SHOPS } from './shops';

export const DESCRIPTIONS = [...OWN, ...PAYMENTS, ...INCOME, ...MONEY_PAGES, ...SHOPS, ...PARTNER, ...COMPANY];
export const OWN_SCREENS = ['BP-01', 'BP-02', 'BP-11'];
