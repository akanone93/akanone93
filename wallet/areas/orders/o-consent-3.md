@w /home/user/wt/w2-02
# ORDER: consent: the suite against the real module, one test for each refusal. Side A
All operations are built and green; read the note first. Worktree /home/user/wt/w2-02, branch work/w2-02, workspace folder wallet/backend.
OWNS: wallet/backend/modules/consent, wallet/backend/fakes/consent-fake, samples of this module, migration 0134 (0130 to 0133 may still be changed where a rule stands in them), wallet/docs/modules/consent.md (status, "Decisions taken here"), wallet/notes/w2-02.md.
DO all, one commit each:
1. `suite::run` against the real module, as wallet/backend/modules/wallets/tests/server/interface.rs does it for its module. What the suite finds (callers, approvals, keys, repeats, samples) is corrected in the module, never in the suite. What cannot pass because a caller is not decided (`consent.SubmitPart`, `consent.ConfirmClosed`) is named in the note, not skipped silently.
2. The nightly job acts on a whole page of items after one look at the holds. Narrow this: a hold placed meanwhile stops every item that has not been acted on yet, without one query for each item (for example small claims, each looked at again just before the call); the size comes from the settings. The test places a hold in the middle of a page.
3. Deletion: one test in which the program stops between two modules and goes on (nothing asked twice), one in which two programs work on the same deletion at once, one in which a dispute opens between two modules.
`consent.SubmitPart` and `consent.ConfirmClosed`: who may call them is not yours to change.
@note wallet/docs/module-howto.md
@note wallet/notes/w2-02.md
@api wallet/backend/modules/consent
@pack modules/consent.md --sec 4,15 --req CNS-051..054,CNS-060..065 --ops consent.ConfirmClosed
