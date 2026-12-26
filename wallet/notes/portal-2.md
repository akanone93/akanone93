<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Operations portal: register, engine, own work and people (W3-08), branch work/portal-2

## State
- `bun run gen` makes `operations/src/*.gen.ts`; `bun run policy` fails if they differ.
- The program signs in with a security key, draws every page of the operations portal from its description, lists in blocks of 50, counts, checks the version, the customer view, queue cases, forms, and signing (change page; S1 beside the call).
- `operations/test/unbuilt.ts` lists the cards without a page: only pages of the business portal (BP).

## Proven (2026-12-26)
`bun run lint`, `types`, `test` (148), `policy`, `build`; browser tests of both portals against the stand-in (61), every delivered role on every page.

## Not built or not proven
- PRT-012 (area of a right, service level), 023 (bulk), 041 (reason codes are in no interface), 042 (open change in place of an action), 062.
- Descriptions are made from the cards: many columns and filters are generic, and sections of single pages have no layout of their own.
- Drafts of configuration, rules and prices; picture comparison of PRT-071; the statement of a direct signature was not checked by a module.
- `rights` is read before the proto has it (`wire.ts`, `ADDED`).

## Traps
- The stand-in refuses by `registers/rights`; it proves the portal against the tables, not the modules.
- A generated string ending in `import` is escaped, or the import check of applications reads it.
- Run `bun run build` before the browser tests: they serve `dist`.
