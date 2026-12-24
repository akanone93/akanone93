@w /home/user/wt/w7-04
# ORDER: reach: Part `ussd`: line, image, page with a secret, sealing; State of a session and simulator; Pages: length, numbering, codes; Speed, breaks and repeats; Payment, PIN and privacy on USSD (W7-04.1, W7-04.2, W7-04.3, W7-04.4, W7-04.5). Side A
Worktree /home/user/wt/w7-04, branch work/w7-04, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/reach*.proto, wallet/backend/modules/reach, wallet/backend/fakes/reach-fake, registers and samples of this module, migrations 0320 to 0329, wallet/docs/modules/reach.md (status, "Decisions taken here"), wallet/notes/w7-04.md.
DO all, one commit each:
1. Part `ussd`: line, image, page with a secret, sealing (PLT-040, PLT-041, PLT-087..089).
2. State of a session and simulator (PLT-086, RCH-066).
3. Pages: length, numbering, codes (RCH-050..053, RCH-065).
4. Speed, breaks and repeats (RCH-054..058).
5. Payment, PIN and privacy on USSD (PRF-018, RCH-059..064).
USSD only; pages of the app are not part of this order. Where the documents ask for an own part, folder or program, build it there and nowhere else. If the module `reach` needs an interface: declarations from the module document, registers, samples, then `python3 ../scripts/orders/new-module.py reach 320`; module and fake pass the suite. The telephone network is a small simulator inside the tests; other modules are reached only through traits with own test implementations. A PIN is never in a log, trace, error, event, database or repeat, and leaves memory at once; what a person typed is never kept in clear.
ATTACK in the tests: a line that claims another telephone number or session; an answer that arrives twice, late or in another session; a session taken up again after a change of the SIM; the network repeats a page and money would move twice; a break after the PIN and before the answer; guesses of the PIN over many sessions and numbers at once; text of another person that forges a page or a menu; a page longer than the network allows in every alphabet; secrets on a page that the network keeps in its history; many sessions that take all places.
@note wallet/docs/module-howto.md
@lines wallet/docs/interfaces-howto.md 1,200
@api wallet/proofs
@pack modules/reach.md --sec 2.1,2.2,2.3,2.4,3.1,3.2,4 --req RCH-066,RCH-050..053,RCH-065,RCH-054..058,RCH-059..064 --ops reach.CheckUssdAccess
