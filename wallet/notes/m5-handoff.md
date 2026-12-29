<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# M5 Finish (branch `feat/m5-finish`)

| Task | State |
|---|---|
| F1 | in work |

## Built

- F1: what is owed (`0450`, `movement/src/owed.rs`, `owed_booking.rs`): `card_payment`,
  `dispute_credit`, `dispute_credit_back`, `chargeback`, `debt_recovery` (`MOV-103`, `MOV-104`,
  `STL-014`).
- F1: the engine as `ClosureParticipant` (`closure.rs`, `MOV-094`).
- F1: the notice of a payment that waits long (`0451`, `tell_waiting`): `movement.pending` with
  `noticeDue`, once.
- F1: a contradiction opens one exception in `settlement` (`0452`, `contradicted.rs`) and alerts
  staff; `movement::Exceptions` offers amount and time with it.
- F1: mandates and containers of a company (`0453`, `company.rs`, `containers.rs`,
  `container_run.rs`; `MOV-056`, `MOV-080`, `MOV-081`).
- F1: reading for whoever has to decide (`0454`, `asked.rs`; W-0027 no. 7).

## Not built, with the place that was read

- For companies the engine program (reserved) must give `Engine::with_confirmers`
  (`identity.VerifyApproval`), `MandateGuard::register_company` and `Directory::may_decide` for
  `COMPANY` and `COMPANY_ALONE`. Without them everything of a company is refused.
- `TRF-024` stays `SPEC`: the engine program (reserved) must give `Claims::offered` from
  `transfers::claim_offers`, `Claims::claimant` from `may_claim`, and `Directory::asks` for
  guardians and joint wallets. Without them the lists are empty. Both halves are tested. The offer
  of `transfers` had a content that the engine would have refused; the engine alone writes it now.
- Single payments of a company (`movement.Quote` with `acting_for`): refused; only files and
  mandates are built.

- `Arrivals::stated` has no reader in the engine program, which is reserved: clearings and
  chargebacks are refused there (`proofs.md` §13.2).
- `card_withdrawal`, and clearings against a hold of a card: refused (`movement.md` §15.7).
- A statement is not bound to the card or the shop that the module names; the connector gives no
  such field (`connectors.md`).
- `MOV-026` stays `SPEC`: the engine program (reserved) must give `with_exceptions` an adapter to
  `SettlementModule::contradicted`. Both halves are tested.
- `MOV-091` stays `SPEC`: `messages` takes no events of `movement` yet, so no message goes out.
  `Configuration::pending_notice_ms` has the default of the setting until the engine program
  (reserved) reads it.

## Traps

- `movement.owed`: who may start what stands twice, in `owed.rs` `fits` and in `owed_fits` (0450).
- `Constraint` `owed_split` means "draw again", not a fault.
