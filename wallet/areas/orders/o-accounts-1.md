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
@note wallet/docs/module-howto.md
@lines wallet/docs/interfaces-howto.md 1,200
@pack modules/accounts.md --sec 2.1,2.2,2.3,2.4,2.5,3.1,3.2,4 --req ACC-001..010,ACC-011..016,ACC-020..025,ACC-030..038,ACC-040..045 --ops account.List,account.Get,account.LinkBankAccount,account.UnlinkBankAccount,account.SetHidden,account.GetPreferences,account.SetPreferences,account.ListEntries,account.GetEntry,account.Search,account.SetOrder,account.SetNote,account.ImportEntries,account.RebuildIndex,account.GetReceipt,account.VerifyDocument
@note wallet/notes/w3-03.md
