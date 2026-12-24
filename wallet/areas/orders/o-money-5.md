@w /home/user/wt/w1-05
# ORDER: movement: Two-step types and unavoidable bookings; Money sent out (W1-05.4, W1-05.6). Side A
Worktree /home/user/wt/w1-05, branch work/w1-05, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/movement*.proto, wallet/backend/modules/movement, wallet/backend/fakes/movement-fake, registers and samples of this module, migrations 0078 and 0079, wallet/docs/modules/movement.md (status, "Decisions taken here"), wallet/notes/w1-05.md.
DO all, one commit each:
1. Two-step types and unavoidable bookings (MOV-100..107).
2. Money sent out (MOV-020..029).
Start: read the note. Everything is green. Step 1 first, because sending needs the hold and its end.
Of §15 these types are opened, each only when every rule of it is built: `claim_transfer` (two steps), `bank_transfer_out` and `instant_out` (outbound); for `MOV-103` and `MOV-104` the shortfall of the types marked ° and `debt_recovery`; `service_step` for the types marked ‡ that the engine already carries. All others stay refused with `WLT-1101`.
A connector and the guard are reached through ports of this module, in the form of `connectors` and `guard`. An instruction is not signed and no permit is asked for in this order: `MOV-111` to `MOV-117` and `MOV-119` belong to a later one, and signing is a decision of the maintainer. So a port `Gate` stands before every sending; as long as it is not wired nothing leaves, the movement stays `authorised` with its hold and can be cancelled later. The tests wire one of their own.
`movement.Resolve` needs evidence of the external system and the approval that the document names; if the generator cannot read a caller or an approval, the operation stays refused and is named in the report.
ATTACK in the tests:
- no answer, an answer after days, two different answers, the same answer twice and side by side, an answer for another request, another amount or currency, from another connector, a "not known" that is too early to be a proof
- the program ends between hold, record, sending, answer and booking, at each step; nothing is sent twice, by another route or without a recorded request; the money of the customer is reserved all the time
- the hold ends while the outcome is unknown; the deadline passes; the wallet is blocked, closed or empty meanwhile
- the capture and the end of the lifetime at the same moment; captures above the reserved sum, in parts, repeated; a report `released` after `captured`
- a shortfall account used by a type that does not name one; a recovery twice at once or below zero
- the module's own role writes a result, a final state or a second instruction with plain SQL
Prove it as well with a random run: many movements with random answers, losses and stops; at the end the ledger balances, each customer paid once or not at all, no hold is left on a final movement.
LEAD (wins over everything above it in this order): edit only inside wallet/. Commit on the branch of the worktree, do not push. End each commit message with exactly these two lines: `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>` and `Claude-Session: https://claude.ai/code/session_014sqvrY5pZg9L7JvvD7kxH9`. Limits and time limits come from settings or registers, never from constants. Money rules stand in the database and are tested as the role of the module, with direct SQL writes that must be refused. Mark a row WIP only if its code exists and runs; a row that is built in part stays SPEC and is named in the note. Access rights, signing, PIN, sessions, approvals, a new library: do not decide; keep it refused, name the question in the report. PTY-093, the purpose `permit` of IDN-078 and callers of consent.SubmitPart stay refused. Never retry a test into green, never `--no-verify`. Another module is hostile: check every answer of a port (owner, currency, amount, identity of the thing asked for). At most 130 calls; do not stop while a part of the order can still be built; if the end comes earlier, commit what is green and say which parts are open.
@note wallet/notes/w1-05.md
@pack modules/movement.md --sec 2.1,2.2,2.3,2.4,2.5,3.1,4,15.1,15.2 --req MOV-100..107,MOV-020..029 --ops movement.Resolve,movement.ReportResult
@pack contracts/connectors.md --sec 6
@api wallet/backend/modules/movement
@api wallet/backend/modules/wallets
@api wallet/backend/modules/connectors
