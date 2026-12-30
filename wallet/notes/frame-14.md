<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Frame part 14: signed settings for every program, program `engine`

State: NOT complete. Points 1 and 2 are built; 3 (`wallet-engine`) and 4 are not begun.

## Proven (tests of `configuration` and `configuration-fake`)

- `Reader::follow` takes an answer of `config.WatchSnapshots`, checks every release by the code
  of the database source and the switches by theirs. Refused: changed content, a document left
  out, an older or renumbered release, a gap, another environment, an unsigned clearing.
- A new program is ready only after an empty answer. Products: only what exists is named.

## Not proven

- No program asks over the wire yet: the loop (ask after `snapshot().number` every
  `POLL_INTERVAL`, until empty) belongs to the program. No start with the real part.
- Notices, state of the institution (suspended functions) and country do not come over the wire.
- A program that starts anew accepts whatever newest number it is told: it remembers none.
- Speed: each snapshot of an answer repeats the evidence of all releases before it.

## Before `engine` can book (decisions needed)

- Nothing turns a country pack into `pricing_limits::PlaceRules`. `taxes.list` names no
  account of a tax (`PRL-004` needs one), and no document says which movement types the keys
  `limits.*` (cash, bill, p2p, contactless, USSD) count. Without it no `movement::Rules` can be
  compiled from a snapshot; no default was invented.
- `Screening::screen` gets no movement ID, and `Missing` becomes `RefusedForSafety`
  (`movement/src/process.rs`). ARC-099 (open, never failed) needs a change there that is more
  than an added method; `movement` belongs to another session.

## Traps

- The generator is run with `make wallet-registers`; an empty list in a sample of `cases.json`
  fails the suite of the fake.
