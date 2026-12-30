@w /home/user/wt/w7-02
# ORDER: trust: Own protections and trusted persons; Warnings; Notices and hints (W7-02.5, W7-02.6, W7-02.9). Side A
Worktree /home/user/wt/w7-02, branch work/w7-02, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/trust*.proto, wallet/backend/modules/trust, wallet/backend/fakes/trust-fake, registers and samples of this module, migrations 0291 to 0293, wallet/docs/modules/trust.md (status, "Decisions taken here"), wallet/notes/w7-02.md.
DO all, one commit each:
1. Own protections and trusted persons (TRS-030..037).
2. Warnings (TRS-040..047).
3. Notices and hints (TRS-070..078).
The interface of the whole module, the emergency stop and its ports are built and green; read the note first and use what is there (once, keys, ports, sweep, stage of the suite).
Reports of fraud, `ListObligations` and `CloseAll` stay refused (next order). Pages are the app's; a row that only a page can fulfil stays SPEC, and the note says so.
What other modules answer comes through the ports; an absent answer is never a yes, and no answer never makes a decision looser. Other modules (`movement`, `risk`) ask through typed functions of this module only where the document names them; who may call them is a question if it does not.
In the database: at most the allowed number of trusted persons and of persons for one trusted person, also for two at the same moment; nobody trusted for oneself; a looser choice acts only after its time and can be withdrawn; the person who pays never confirms as trusted person, also after a change of role; a notice needs a second, different member of staff and an end; an answer to a warning belongs to one quote and is final.
A trusted person sees name, amount, payee, warnings and time of one payment, nothing else. An answer to a warning counts only with the proof of the phone or the USSD session, handed on to `risk` unchanged.
Repair the suite's two findings for `CreateStopCode` only if the document allows it; the code is never stored to be shown again.
ATTACK in the tests: inviting oneself, a minor, an unverified person or a third one; accepting an invitation of somebody else or an expired one; two acceptances at once over the limit; loosening acting at once, twice, or after its withdrawal; the payer confirming; an answer after the time or for another payment; a resignation that opens the scope; a warning answered for another quote, by another person, without proof or twice; a hint that lowers something, a stale one, a contradicting one; a warning whose text is missing; a notice by one person, too long, or in too few languages.
@note wallet/docs/module-howto.md
@note wallet/notes/w7-02.md
@pack modules/trust.md --sec 2.3,2.4,2.6,3.2,4.4,6,8,9,15,16 --req TRS-030..037,TRS-040..047,TRS-070..078 --ops trust.GetProtection,trust.SetProtection,trust.InviteTrustedPerson,trust.RemoveTrustedPerson,trust.AnswerInvitation,trust.Resign,trust.GetWarning,trust.AnswerWarning,trust.GetWarningReport,trust.PublishFraudNotice,trust.EndFraudNotice
