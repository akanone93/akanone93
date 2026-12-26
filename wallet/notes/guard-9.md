<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# guard-9: `wallet-pin` and `wallet-guard` as programs (W0-09, W2)

State: crate `door`, both programs, tests over TLS. Run as `wallet-pin <settings>`, `wallet-guard <settings>` (`name value` lines, file mode 600; names are in each `main.rs`).
Proven: refused certificates (other part, none, ended, too long, other cell), operation not of the part, envelope repeated or bound to another act, five wrong PINs over two instances and a hard stop, a report once over two instances and a hard stop.

## For `identity`, `movement`, `gate`
- Address: `https://<host>:<port>/wallet.v1.PinService/<Op>` and `/wallet.v1.GuardService/<Op>`; TLS 1.3, client certificate with one URI `spiffe://<cell>.<env>/<part>`, life at most 1 h. The certificate of the program has the same form (`pin`, `guard`); no DNS name is checked.
- `POST`, `content-type: application/json`; `pin.CheckPin` and `SetPin` need `wallet-key: <uuid>`. Members as in the `.proto` (`camelCase` or `snake_case`), unknown ones refused, bytes and statements in padded Base64, `content` of a confirmation as text.
- `pin` (caller `identity`): all ten operations.
- `guard`: `engine` RequestPermit, GetPermit, EndMandate, EndDestination; `identity` RegisterKey, EndKey, ReportPhoneChange; `pin` ReportPinSet; `staff` EndDestination, ApplyStaffKeys, ApplyReleases, ProposePolicy, SignPolicy, ObjectPolicy; `watch` PutCover, PutStop.
- Errors: `{"code": <connect word>, "message": "WLT-nnnn REASON"}`, with `attemptsLeft`, `retryAfterSeconds`, `again` where known. 400 refused, 403 `WLT-0005`, 409 key reused, 503 not available. No answer means unknown: ask again with the same content.
- Differences from the `.proto`: `guard.md` §14.

## Next
- Guard operations that are not served (`guard.md` §14); then a permit through the program. NOT PROVEN here: the same permit once after a hard stop through `wallet-guard` (in process only, `tests/stored.rs`): the real program takes no test fixtures, so it needs ceremony, policy and enrolment over the wire.
- Keys from a key service instead of files (`GRD-043`); database over TLS (now only this machine).
- GRD-044: `guard/src` with its program has 8,021 lines without tests and comments, over 8,000; `door` has 946, over the 700 asked. Needs a decision record or a cut.
- Rare and polish: limits of the door as settings, rate of refused handshakes in a record, rereading settings keys.

## Traps
- `cargo run` in `wallet/backend` can change its `Cargo.lock`.
- Test certificates come from `openssl ca` (`door/tests/support/pki.rs`); Docker is needed.
