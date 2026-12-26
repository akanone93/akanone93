<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Operations portal: register, engine, own work and people (W3-08), branch work/portal-2

## State
- `bun run gen` makes `operations/src/*.gen.ts`; `bun run policy` fails if they differ.
- The program signs in with a security key, locks after 5 min, renews every 8 s, draws navigation, find box, described pages (own work, people, money, risk, service), customer view, queue kinds, forms and sending of actions that need no signature.
- `operations/test/unbuilt.ts` lists the cards without a page; it only gets shorter.

## Proven (2026-12-26)
`bun run lint`, `types`, `test` (145), `policy`, `build`; browser tests of both portals against the stand-in (29).

## Not built or not proven
- Signing (OP-06 and every class above `S0`): the interface gives no statement. Drafts: no operation.
- `rights` is read before the proto has it (`wire.ts`, `ADDED`); remove once the tables are made from it.
- Lists as tables with filters and blocks of 50, export, bulk, counts, version check, reason texts, open change in place of an action.
- Cases of OP-03 are words only; pages read with what the address holds; no picture comparison.

## Traps
- The stand-in refuses by `registers/rights`; it proves the portal against the tables, not the modules.
- A generated string ending in `import` is escaped, or the import check of applications reads it.
- `wallets/cases.json` names shared objects as `{"$": name}`.
