<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Portal kit, parts of the reference (W0-12), branch work/portal-1

## State
All files of the extension §4 are in the kit, texts in `messages/en.ts`, each folder with a sample and
tests: money, states, sign, act, phone, text, work, case, table, forms, flow, proof, evidence, charts,
viz, frame, app. UIX rows of the kit are `WIP`.

## Proven (2026-12-26)
`bun run policy`, `lint`, `types`, `test`, `build`; all sample browser tests (8 widths, both directions,
reduced motion, access rules, content policy) and the portal browser tests passed. The words check runs
in `build`; the list check is `table.browser.ts`; the state checks are the `*.browser.ts` of each part.

## Changes against the reference
- Money in charts and fields is whole minor units (`bigint`), formatted by the caller.
- Left out because a tested kit part replaces them: its `Rekey`, `Reveal`, `DecisionDock`, `Digest`, `useKeys`.
- Some inset shadows and corner values that the standard does not name became borders or standard values.
- The reveal asks no reason from a list; the application asks before it calls the server.

## Next
A review that compares the parts with the approved pictures; none was made. Some functions of the taken
files are longer than 60 lines.

## Traps
- A biome run with `--write` over a file that does not parse can damage it.
- A table only for screen readers stands in a `div.sr-only`, or it widens a phone.
- `Once` keeps one key per request; do not add a second send path beside it.
