<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Business portal and public pages (W5-08), branch work/portal-3

## State
- `portal/public/`: program of its own (plain DOM, `kit/src/public`): BP-90, 91, 93, 94 (stop), 95 (state, help).
  BP-92 refuses every code.

- `kit/src/phone/approval.ts` (`Desk`): the course of an approval for point 3; no page uses it yet, so
  PRT-520 to 526 stay `SPEC`. The content digest comes from the caller.

## Proven
`types`, `test` (160), `policy`, `build`; `playwright test public` (5) under the content policy. 12 kB of script.

## Not built
- Interfaces lack: `merchant.OpenCheckout` (BP-92), `pricing.GetFeeList`/`GetRates` (BP-95), a code in
  `trust.KeepStop` (BP-94), company name, PDF and QR on `OpenInvoice` (BP-91), app link format, brand content.
- Not done: PRT-562 limits and timing (server), PRT-565 time on a slow line, pictures of PRT-582.
- Points 1 to 4 and 6 of the order: kit move, sign-in and session, PhoneSheet flow, pages BP-01 to BP-84,
  PRT-012, 023, 042, 062.

## Traps
- Imports with `..` are refused in applications: `public/src` is flat.
- Run `bun run build` before the browser tests.
