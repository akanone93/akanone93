// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import type { ReactNode } from 'react';

export type Column<T> = {
  key: string;
  head: string;
  cell: (row: T) => ReactNode;
  /** title: main line of the card. amount, state: right side of the card. detail: second line. wide: only in the table, where there is room. */
  role: 'title' | 'amount' | 'state' | 'detail' | 'wide';
  /** For `wide`: the width of the table itself, in px, from which the column is shown. */
  from?: 480 | 760 | 960;
  align?: 'end';
  sortable?: boolean;
  width?: string;
};
export type Sort = { key: string; dir: 'asc' | 'desc' };

/** Measured on the table, not on the window: the same table stands in a page and in a narrow card. */
export const ROOM = {
  480: 'hidden @min-[480px]:table-cell',
  760: 'hidden @min-[760px]:table-cell',
  960: 'hidden @min-[960px]:table-cell',
};

export const atEnd = <T>(c: Column<T>): boolean => c.align === 'end' || c.role === 'amount';
export const room = <T>(c: Column<T>): string | false => c.role === 'wide' && ROOM[c.from ?? 760];
export const LONG = 200;
export const ROW_LINK =
  'outline-none after:absolute after:inset-0 focus-visible:after:outline-2 focus-visible:after:-outline-offset-2 focus-visible:after:outline-white';
