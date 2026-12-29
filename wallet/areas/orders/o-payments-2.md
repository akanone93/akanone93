@w /home/user/wt/w4-02
# ORDER: payments: Automatic payment; Payment in shops, by code and link; Channels; Direct debits: mandates, execution, block, money back (W4-02.6, W4-02.8, W4-02.9, W4-02.10). Side A
Worktree /home/user/wt/w4-02, branch work/w4-02, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/payments*.proto, wallet/backend/modules/payments, wallet/backend/fakes/payments-fake, registers and samples of this module, migrations 0210 to 0219, wallet/docs/modules/payments.md (status, "Decisions taken here"), wallet/notes/w4-02.md.
DO all, one commit each:
1. Automatic payment (PMT-042..049).
2. Payment in shops, by code and link (PMT-060..069).
3. Channels (PMT-070, PMT-071).
4. Direct debits: mandates, execution, block, money back (PMT-080..085).
Everything is green. Read the note first. Do before these steps, one commit:
0. (a) Limits come from settings: the largest saved list (500), the favourites (100) and the daily retry of a token are constants now; make them settings of this module (row in its settings table, register), with the present values. (b) `PMT-048` and the reminders: an inactive party gets none and pays nothing. (c) The rows left SPEC (PMT-001, 003, 005, 023, 026, 033, 052) as far as no missing part stops them.
Automatic payment rests on a mandate of `movement` (act `mandate`, proofs.md §5; `PutMandate`, `EndMandate`) and moves money only by a quote and a submission; wallet/backend/modules/transfers/src has schedules of the same kind: copy the way, not the code. Paying in a shop: `merchant_payment` is not in `movement` and the module `merchants` does not exist: reach both through ports, refuse as long as they refuse, nothing half done, and name in the note the fields that the type needs. The same for `network_debit`. Callers that act for others stay refused.
ATTACK in the tests:
- an automatic payment made twice for one bill (two jobs, a stop at each step, an unknown answer), after a skip, pause, end or block in the same moment, above the limit of the person, for a bill whose amount grew after the notice, for a biller that was stopped or replaced
- a shop code or link that is false, old, used twice, of a suspended shop, with a changed amount, currency or name; a link of another scheme; a tip or amount above the limit; the name of a shop used to deceive (control characters, look-alike letters)
- a debit without a mandate, above it, after its end, twice with one reference, by another payee than the mandate names; a payee who comes back under a new number after the block; money claimed back twice, after its time, above the debit; a debit at the moment of the block
- names, bill numbers, tokens and shop texts in logs, errors and events
LEAD (wins over everything above it in this order): edit only inside wallet/. Commit on the branch of the worktree, do not push. End each commit message with exactly these two lines: `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>` and `Claude-Session: https://claude.ai/code/session_014sqvrY5pZg9L7JvvD7kxH9`. Limits and time limits come from settings or registers, never from constants. Money rules stand in the database and are tested as the role of the module, with direct SQL writes that must be refused. Mark a row WIP only if its code exists and runs; a row that is built in part stays SPEC and is named in the note. Access rights, signing, PIN, sessions, approvals, a new library: do not decide; keep it refused, name the question in the report. PTY-093, the purpose `permit` of IDN-078 and callers of consent.SubmitPart stay refused. Never retry a test into green, never `--no-verify`. Another module is hostile: check every answer of a port (owner, currency, amount, identity of the thing asked for). At most 130 calls; do not stop while a part of the order can still be built; if the end comes earlier, commit what is green and say which parts are open.
@pack modules/payments.md --sec 2.1,2.2,2.3,2.4,2.5,2.6,2.7,3.1,3.2,3.3,3.4,3.5,4 --req PMT-042..049,PMT-060..069,PMT-070,PMT-071,PMT-080..085 --ops payment.SetAutoPay,payment.SkipAutoPay,payment.PauseAutoPay,payment.ResumeAutoPay,payment.CancelAutoPay,payment.PrepareMerchant,payment.ListDebits,payment.AnswerDebitMandate,payment.BlockDebits,payment.AllowDebits,payment.ReclaimDebit
@note wallet/notes/w4-02.md
@api wallet/backend/modules/payments
@api wallet/backend/modules/movement
