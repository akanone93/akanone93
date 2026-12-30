@w /home/user/wt/w4-02
# ORDER: payments: Catalogue; Checking a bill; Paying and outcome; Codes for prepaid; Saved billers and reminders; Airtime and data (W4-02.1, W4-02.2, W4-02.3, W4-02.4, W4-02.5, W4-02.7). Side A
Worktree /home/user/wt/w4-02, branch work/w4-02, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/payments*.proto, wallet/backend/modules/payments, wallet/backend/fakes/payments-fake, registers and samples of this module, migrations 0210 to 0219, wallet/docs/modules/payments.md (status, "Decisions taken here"), wallet/notes/w4-02.md.
DO all, one commit each:
1. Catalogue (PMT-001..006).
2. Checking a bill (PMT-010..016).
3. Paying and outcome (PMT-020..026).
4. Codes for prepaid (PMT-030..036).
5. Saved billers and reminders (PMT-040, PMT-041).
6. Airtime and data (PMT-050..054).
Start: the module has no interface yet: write it first after wallet/docs/interfaces-howto.md (all operations of the module document, also those of later parts), then the skeleton with `python3 ../scripts/orders/new-module.py payments 210`. Module and fake pass the suite; operations of later steps answer `FeatureDisabled`; wallet/backend/modules/transfers is a recent example of this form. Other modules and billers are reached only through traits of this module. This module books nothing: every payment is a quote and a submission of `movement`. Another helper adds `bill_payment`, `airtime_purchase` and `prepaid_purchase` to `movement` just now: use the names of the interface and own implementations in the tests.
ATTACK in the tests:
- the biller answers a bill of another number, a negative, huge or changed amount, another currency, twice, late or nothing; the amount changed between the check and the payment; a bill paid twice by two persons or two phones at once; an old check used again
- an unknown outcome shown as paid or as failed, or sent again as a new payment; a stop at each step
- the token of a prepaid purchase read by another person, by staff, in a log, event, error or list; the token asked for again and again; a token that never comes; two tokens for one purchase
- text, name and links of a biller in the page of the customer; a biller that is stopped or not approved; a saved biller of another person by its ID
- an airtime number that is wrong or of another operator; the same purchase twice in a short time, limits from settings, also side by side
LEAD (wins over everything above it in this order): edit only inside wallet/. Commit on the branch of the worktree, do not push. End each commit message with exactly these two lines: `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>` and `Claude-Session: https://claude.ai/code/session_014sqvrY5pZg9L7JvvD7kxH9`. Limits and time limits come from settings or registers, never from constants. Money rules stand in the database and are tested as the role of the module, with direct SQL writes that must be refused. Mark a row WIP only if its code exists and runs; a row that is built in part stays SPEC and is named in the note. Access rights, signing, PIN, sessions, approvals, a new library: do not decide; keep it refused, name the question in the report. PTY-093, the purpose `permit` of IDN-078 and callers of consent.SubmitPart stay refused. Never retry a test into green, never `--no-verify`. Another module is hostile: check every answer of a port (owner, currency, amount, identity of the thing asked for). At most 130 calls; do not stop while a part of the order can still be built; if the end comes earlier, commit what is green and say which parts are open.
@pack modules/payments.md --sec 2.1,2.2,2.3,2.4,2.5,2.6,2.7,3.1,3.2,3.3,3.4,3.5,4 --req PMT-001..006,PMT-010..016,PMT-020..026,PMT-030..036,PMT-040,PMT-041,PMT-050..054 --ops payment.ListBillers,payment.ListProducts,payment.SetBillerState,payment.GetBillerStatistics,payment.GetBill,payment.ReportBillMismatch,payment.PrepareBill,payment.ListPurchases,payment.GetToken,payment.SendToken,payment.SaveBiller,payment.ListSavedBillers,payment.RemoveBiller,payment.PrepareAirtime,payment.SaveFavourite,payment.RemoveFavourite
@note wallet/docs/module-howto.md
@lines wallet/docs/interfaces-howto.md 1,200
@api wallet/backend/modules/movement
