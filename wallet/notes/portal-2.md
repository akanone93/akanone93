<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Operations portal: register, engine, own work and people (W3-08), branch work/portal-2

## State
- `bun run gen` makes `operations/src/*.gen.ts` from the cards, `.proto` files and error tables; `bun run policy` fails if they differ.
- Built: `client.ts`, `wire.ts` (strict reader), `guard.ts`, `parts.ts`, `view.ts`, `action.ts`, `engine.ts`, descriptions of OP-01 to OP-19, `view-page.tsx`.
- The reveal of the kit asks for a reason code.

## Proven (2026-12-26)
`bun run lint`, `types`, `test` (144), `policy`, `build`, portal browser tests (12); kit work samples (7) after the reveal change.

## Not built, so the rows stay WIP
- The program (`main.tsx`) does not draw the described pages: no router, navigation on screen, sign-in ceremony (OP-01) or wall session.
- Action sheets, reason and value forms, sign sheet wiring, drafts, columns as a table, per-section reads of OP-11 and per-kind cases of OP-03.
- `engine.ts` asks all reads of a page at once with what the address holds; reads that need a choice get an empty request.
- Browser tests and pictures of the pages (`PRT-071`); the other card files.

## Next
Wire `guard`, `engine` and `view-page` into `main.tsx` behind a session, then actions from `action.ts` with `Once`.

## Traps
- The stand-in refuses by `registers/rights`; it proves the portal against the tables, not the modules.
- A generated string ending in `import` is escaped, or the import check of applications reads it.
- `wallets/cases.json` is an object with `cases`, the others are lists.
