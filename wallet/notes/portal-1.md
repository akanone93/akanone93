<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Portal kit, parts of the reference (W0-12), branch work/portal-1

## State
Not complete. Built: money, states, signing (`sign`, `act`), `phone`, plain text, `work` (action, second
entry, change list, decision dock, reveal, live list), frame parts (session end, level bar, environment,
find box, page keys, part fault, past view, watermark), safety frame with Stop, one bar chart, content
policy and first-page size checks. UIX rows of these parts are `WIP`.

## Proven (2026-12-26)
`bun run policy`, `lint`, `types`, `test`, `build`, both Playwright runs: all passed.

## Next
Not taken from the reference: `flow`, `proof` (proof strip, traces), `table` (10,000 rows, account tree),
`forms`, `viz` (other charts), `evidence`, the rest of `work` (queue, workbench, signatures, difference,
history), the full workspace frame (header, grouped side bar, subject bar) and the safety service level.
The reference checks `list` and `states` are not carried over for them; `words` already runs in `build`.
Copied unchanged except import paths, those `ui` files pass `tsc`; open are biome findings, texts into
`messages/en.ts`, files over 500 lines, long functions, samples and tests.

## Traps
- The parts built here follow the look of the reference but are leaner; compare them with the pictures.
- The content policy check covers the two portal shells, not the sample pages of the parts.
- A part that shows a table only for screen readers wraps it in a `div.sr-only`, or it widens a phone.
- `Once` keeps one key per request; do not add a second send path beside it.
