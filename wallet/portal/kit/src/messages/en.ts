// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Every text that the portals show, in English. A part receives its texts from here. */
export const en = {
  lang: 'en',
  dir: 'ltr',
  operations: {
    name: 'Operations',
    home: 'Operations, home',
    sections: 'Sections',
    today: {
      nav: 'Today',
      title: 'Today',
      sub: 'The state of the institution on this business day.',
      emptyTitle: 'Nothing to show',
      emptyHint: 'This portal is not connected to any records.',
    },
  },
  business: {
    name: 'Business',
    home: 'Business, home',
    sections: 'Sections',
    overview: {
      nav: 'Overview',
      title: 'Overview',
      sub: 'Payments and balances of the company.',
      emptyTitle: 'Nothing to show',
      emptyHint: 'This portal is not connected to any records.',
    },
  },
} as const;
