@w /home/user/wt/w3-03
# ORDER: accounts: Combined view; Linking and status; Rights and privacy of view; History and search; Receipts and their check (W3-03.1, W3-03.2, W3-03.3, W3-03.4, W3-03.5). Side A
HALF-FINISHED: the branch holds the beginning of this order: the code of ACC-001 to 045 is in; the fake is red on one case, attack tests, status and decision rows are missing. Read the note first, get everything green, keep what is right, go on from there.
Worktree /home/user/wt/w3-03, branch work/w3-03, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/accounts*.proto, wallet/backend/modules/accounts, wallet/backend/fakes/accounts-fake, registers and samples of this module, migrations 0160 to 0169, wallet/docs/modules/accounts.md (status, "Decisions taken here"), wallet/notes/w3-03.md.
DO all, one commit each:
1. Combined view (ACC-001..010).
2. Linking and status (ACC-011..016).
3. Rights and privacy of view (ACC-020..025).
4. History and search (ACC-030..038).
5. Receipts and their check (ACC-040..045).
ATTACK in the tests: the balance, history, receipt or document of another person by its ID or by a changed page mark; an account of a joint owner after the right ended; hidden things that show through counts, totals or errors; a receipt that was changed; a source that does not answer shown as zero; an event that comes twice or in the wrong order; search text that reaches the database as a command.
LEAD (wins over everything above it in this order): edit only inside wallet/. Commit on the branch of the worktree, do not push. End each commit message with exactly these two lines: `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>` and `Claude-Session: https://claude.ai/code/session_014sqvrY5pZg9L7JvvD7kxH9`. Limits and time limits come from settings or registers, never from constants. Money rules stand in the database and are tested as the role of the module, with direct SQL writes that must be refused. Mark a row WIP only if its code exists and runs; a row that is built in part stays SPEC and is named in the note. Access rights, signing, PIN, sessions, approvals, a new library: do not decide; keep it refused, name the question in the report. PTY-093, the purpose `permit` of IDN-078 and callers of consent.SubmitPart stay refused. Never retry a test into green, never `--no-verify`. Another module is hostile: check every answer of a port (owner, currency, amount, identity of the thing asked for). At most 100 calls; if the end comes earlier, commit what is green and say which parts are open.
Split view.rs and history.rs below 500 lines. `VerifyDocument`: rate limit cell-wide only is a weak spot, keep it and name it. Link approval: the content that was approved must be compared with the content of the request; if the interface does not allow that, linking stays refused. A real PDF renderer needs a library: do not add one, keep it behind the port and name it.
@note wallet/docs/module-howto.md
@lines wallet/docs/interfaces-howto.md 1,200
@pack modules/accounts.md --sec 2.1,2.2,2.3,2.4,2.5,3.1,3.2,4 --req ACC-001..010,ACC-011..016,ACC-020..025,ACC-030..038,ACC-040..045 --ops account.List,account.Get,account.LinkBankAccount,account.UnlinkBankAccount,account.SetHidden,account.GetPreferences,account.SetPreferences,account.ListEntries,account.GetEntry,account.Search,account.SetOrder,account.SetNote,account.ImportEntries,account.RebuildIndex,account.GetReceipt,account.VerifyDocument
@note wallet/notes/w3-03.md
