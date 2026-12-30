<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Frame part 12: stops of a person, stops in identity, key counter, approval header

## State and proven

- A stop of a person at the door refuses changes except the table of `kit/program/src/stopped.rs`.
- `identity` asks the watch orders; its end-to-end test passes (the 401 was a seed without
  `last_token_at`, so the session was locked).
- A sign-in with a key counter that does not rise is refused and recorded (`KEY_COUNTER_BACK`).
- `wallet-approval` reaches `Call::approval`; `kit/program/src/approved.rs` makes evidence only
  from the answer of `identity`, tested with a fake.

## Not done

- Rights of staff (`STF-020`) are not read by any program: no document gives the form of a signed
  key list beyond the ceremony, and no path makes the first `access_admin` assignments
  (staff.md, decisions). Staff without them stay refused (403). Maintainer decides both.
- No acting part declares its content to the request layer, so operations with a mark still
  refuse a session with `wallet-approval`; `Confirming` has no network implementation.
- identity.md names no operation that withdraws a question.
- The key counter is not checked at approvals of staff changes.

## Traps

- `IDN-124/a` (every request of a stopped person refused) differs from trust §4.1/§4.3 (reading
  and lifting stay open): the door follows trust, `identity` follows `IDN-124/a`, so a stopped
  person cannot lift through `identity`. Maintainer decides.
