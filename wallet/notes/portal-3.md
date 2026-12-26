<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Business portal and public pages (W5-08), branch work/portal-3

## State
- Engine of described pages in `kit/src/engine` and `kit/src/pages`; both portals have own generated tables.
- `portal/business/`: passkey sign-in, company, header, tabs, idle end, stop, BP-01 to BP-84 as
  descriptions (`src/pages`), file upload. `portal/public/`: BP-90, 91, 93, 94, 95; BP-92 refuses.

## What interfaces lack (stays refused)
- Approval ID on a repeated request, and a way to withdraw a question: every marked operation.
- Modules `merchant`, `transfer`, `payment`, `pricing`: BP-16, 17, 23, 32, 48 to 56, 59 to 61, 92, fees.
- The number after a scan (BP-01 QR sign-in); content digest of a question (the record is compared instead).
- `trust.KeepStop` takes no code; `OpenInvoice` gives no company name, PDF or QR; no app link format.
- Lists, numbers and nested values of a request (invoice lines, rules, users): the form says so.
- Open change of a company names no operation, so PRT-042 shows only staff changes.

## Not built
- Sections, sentences and figures of the cards beyond lists and parts (overview, verdicts, charts, BP-02
  invitations, PRT-570 sentences); filters are those of the operation; confirmed-not-sent after a reload.
- Pictures of PRT-582, PRT-580 against modules, slow-line times. No list offers bulk actions (PRT-023).

## Traps
- Imports with `..` are refused in applications.
- `bun run build` before the browser tests: they serve `dist`.
