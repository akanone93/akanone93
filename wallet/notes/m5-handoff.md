<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# M5 Finish (branch `feat/m5-finish`)

| Task | State |
|---|---|
| F1 | ready; what needs the reserved engine program stands below |
| F2 | in work |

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
- F1: the day of execution from the cut-off time of the network of the route
  (`configuration::calendar::execution_day`, `Route::network`; W-0027 no. 15).
- F1: money received that was decided and not booked is booked by the job (`0455`, `arriving.rs`).
  A fault of before is gone: two reports that decided differently could credit a wallet while the
  movement said `held`.
- F2: checks of documents by the public are counted for each network address (`0456`,
  `accounts/src/receipt.rs`; `ACC-044`).
- F2: a refusal can carry a list of names (`kit/errors/src/names.rs`; W-0027 no. 14). `WLT-1811`
  names all missing items, `WLT-1800` the other ways that the institution offers (`TRF-007`,
  `TRF-031`). For the program of `transfers`: `Rules::ways` comes from `config.features`, and
  `Remittances::sender_lacks` from the verified data of `parties`.

## Not built, with the place that was read

- For companies the engine program (reserved) must give `Engine::with_confirmers`
  (`identity.VerifyApproval`), `MandateGuard::register_company` and `Directory::may_decide` for
  `COMPANY` and `COMPANY_ALONE`. Without them everything of a company is refused.
- `TRF-024` stays `SPEC`: the engine program (reserved) must give `Claims::offered` from
  `transfers::claim_offers`, `Claims::claimant` from `may_claim`, and `Directory::asks` for
  guardians and joint wallets. Without them the lists are empty. Both halves are tested. The offer
  of `transfers` had a content that the engine would have refused; the engine alone writes it now.
- Money to other banks stays refused in the programs: `Current` of the engine program (reserved)
  must hand `execution_day` on to its `Reader`, and `Configuration::sending` must name
  `Route::network`.
- `MOV-031` stays `SPEC`: crediting and its event are tested, also after a crash. Its method is
  `E`, and the message to the receiver needs `messages` with the events of `movement` (F5, F9).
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
