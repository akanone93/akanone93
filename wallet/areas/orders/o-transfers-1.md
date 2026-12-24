@w /home/user/wt/w3-04
# ORDER: transfers: Payees and finding the receiver; Name check; Kinds of transfer (W3-04.1, W3-04.2, W3-04.3). Side A
Worktree /home/user/wt/w3-04, branch work/w3-04, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/transfers*.proto, wallet/backend/modules/transfers, wallet/backend/fakes/transfers-fake, registers and samples of this module, migrations 0200 to 0209, wallet/docs/modules/transfers.md (status, "Decisions taken here"), wallet/notes/w3-04.md.
DO all, one commit each:
1. Payees and finding the receiver (TRF-001..010).
2. Name check (TRF-011..015).
3. Kinds of transfer (TRF-020..022, TRF-027..029).
Start: the module has no interface yet: write it first after wallet/docs/interfaces-howto.md (all operations of the module document, also those of later parts), then the skeleton with `python3 ../scripts/orders/new-module.py transfers 200`. Module and fake pass the suite; `suite::run` also runs against the real module; operations of later steps answer `FeatureDisabled`. Other modules are reached only through traits of this module; the tests have own implementations. This module books nothing and moves nothing: every payment is a quote and a submission of `movement`.
A payment to an outside account and a transfer whose type `movement` does not carry yet is refused, never half done; name in the note exactly what `movement` must add (type, fields, codes).
ATTACK in the tests:
- finding out by many questions who has a wallet, with which name, or that a person is blocked: same answer and same steps for unknown, hidden and blocked, limits from the settings, also side by side
- a payee of another person by its ID; a saved payee whose number now belongs to somebody else
- a name check that is old, of another account, repeated or answered by nobody taken as a yes; the name changed after the confirmation
- a prepared transfer used twice, by somebody else, after its end, or with another amount, currency or receiver than was shown
- the same request twice at once and after a stop at each step; an unknown answer of `movement` sent again as a new payment
- names, numbers and notes in logs, errors and events
LEAD (wins over everything above it in this order): edit only inside wallet/. Commit on the branch of the worktree, do not push. End each commit message with exactly these two lines: `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>` and `Claude-Session: https://claude.ai/code/session_014sqvrY5pZg9L7JvvD7kxH9`. Limits and time limits come from settings or registers, never from constants. Money rules stand in the database and are tested as the role of the module, with direct SQL writes that must be refused. Mark a row WIP only if its code exists and runs; a row that is built in part stays SPEC and is named in the note. Access rights, signing, PIN, sessions, approvals, a new library: do not decide; keep it refused, name the question in the report. PTY-093, the purpose `permit` of IDN-078 and callers of consent.SubmitPart stay refused. Never retry a test into green, never `--no-verify`. Another module is hostile: check every answer of a port (owner, currency, amount, identity of the thing asked for). At most 130 calls; do not stop while a part of the order can still be built; if the end comes earlier, commit what is green and say which parts are open.
@note wallet/docs/module-howto.md
@lines wallet/docs/interfaces-howto.md 1,200
@pack modules/transfers.md --sec 2.1,2.2,2.3,2.4,2.5,2.6,2.7,2.8,3.1,3.2,3.3,3.4,3.5,3.6,4 --req TRF-001..010,TRF-011..015,TRF-020..022,TRF-027..029 --ops transfer.ResolveReceiver,transfer.ListPayees,transfer.AddPayee,transfer.RemovePayee,transfer.CheckPayee,transfer.SetFindable,transfer.ListEvidence,transfer.Prepare,transfer.SetInstantPayments
@api wallet/backend/modules/movement
