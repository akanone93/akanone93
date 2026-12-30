@w /home/user/wt/w2-02
# ORDER: consent: Deletion of the account; Retention and holds; Register, location, minors, incidents and marketing (W2-02.4, W2-02.5, W2-02.6). Side A
HALF-FINISHED: the branch holds the beginning of this order: the missing tests are written, clippy is red at tests/server/later.rs:115, the parts themselves are not begun. Read the note first, get everything green, keep what is right, go on from there.
Worktree /home/user/wt/w2-02, branch work/w2-02, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/consent*.proto, wallet/backend/modules/consent, wallet/backend/fakes/consent-fake, registers and samples of this module, migrations 0130 to 0139, wallet/docs/modules/consent.md (status, "Decisions taken here"), wallet/notes/w2-02.md.
DO all, one commit each:
1. Deletion of the account (CNS-050..054).
2. Retention and holds (CNS-060..065).
3. Register, location, minors, incidents and marketing (CNS-070..085, SCR-162, SCR-163).
FIRST, own commit: the tests that the last helper left out (see the note): notice repeated after a failure, reminder of a deadline, `sweep`, approval, giving by an agent and by a guardian, expiry, correction, pages of the lists, CNS-047 masking, and `suite::run` against the real module. A fault found this way is corrected.
`SCR-162` and `SCR-163`: only what this module can do. Deletion never touches what the law or a hold keeps; other modules are asked through traits of this module.
ATTACK in the tests: deleting the account of another person; deletion while a payment, a dispute or a hold is open; a hold that one person sets and lifts; a retention rule shorter than the law of the country pack; a stop in the middle of a deletion and going on; a register entry changed without a trace; a use of the location without consent; a child treated as an adult.
@note wallet/docs/module-howto.md
@note wallet/notes/w2-02.md
@api wallet/backend/modules/consent
@pack modules/consent.md --sec 2.5,2.6,2.7,2.8,2.9,2.10,3.3,3.4,3.5,15,16 --req CNS-050..054,CNS-060..065,CNS-070..085 --ops consent.PreviewDeletion,consent.ConfirmClosed,consent.PlaceHold,consent.LiftHold,consent.GetRetentionReport,consent.ListHolds,consent.GetRegister,consent.RecordIncident,consent.UpdateIncident,consent.ListAffected,consent.ListIncidents
