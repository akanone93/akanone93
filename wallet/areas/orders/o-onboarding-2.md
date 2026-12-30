@w /home/user/wt/w2-06
# ORDER: onboarding: Closing; Regular review of the data; Linking, assisted and USSD registration; Minors and organisations (W2-06.7, W2-06.8, W2-06.5, W2-06.6). Side A
Worktree /home/user/wt/w2-06, branch work/w2-06, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/onboarding*.proto, wallet/backend/modules/onboarding, wallet/backend/fakes/onboarding-fake, registers and samples of this module, migrations 0151 to 0154, wallet/docs/modules/onboarding.md (status, "Decisions taken here"), wallet/notes/w2-06.md.
DO all, one commit each:
1. Closing (ONB-070..076).
2. Regular review of the data (ONB-077..080).
3. Linking, assisted and USSD registration (ONB-050..057).
4. Minors and organisations (ONB-060..063).
Everything of W2-06.1 to .4 is built and green on this branch; read the note first and use what is there (applications, steps, once, keys, ports, settings, jobs). The closing comes first, because it holds the most rules.
Pages and menus are of the app and `ussd`; a row that only they can fulfil stays SPEC, and the note says so. What other modules answer comes through the ports; an absent answer is never a yes: no answer to the obligation check is an obligation, no answer of the register is no match, no answer of the rating is the shortest review.
In the database: one open closing for a party, also for two at once; `closed` only after the wait and a second, empty check of the obligations; each step of the end (wallets, cards, sessions, party, deletion) asked once with a key that a repeat uses again, saved before it is asked, what was never tried first; a closing by the institution only with a reason class, two different members of staff and the notice; one first use for an assisted application; the limit of assisted applications counts under a lock; a minor only with a proven guardian who is not the minor.
Neither agent nor staff ever see data of the applicant after sending, and never give number or PIN from their own device or outlet. Bank customers found are never told, not in answer, error, event, log or time. No personal data in measures and events.
Where the document names no caller or operation (measures, participants, events that come in), use what the interface on this branch declares; what is missing there stays refused and is a question.
ATTACK in the tests: closing with a balance, a loan, an open payment, a silent participant, a payment that comes in during the wait or between check and close; cancelling after the end or by another person; two closings at once; a crash after each step of the end; staff closing a relative, alone, without notice; an agent who proves the number or sets the PIN himself, reads the data, or reports a first use twice; more assisted applications than allowed at one moment; linking with one factor, with several matches, to the bank customer of somebody else; a guardian who is no guardian; an age one day below the limit; a review that lowers the level twice or gives back more than before.
@note wallet/docs/module-howto.md
@note wallet/notes/w2-06.md
@pack modules/onboarding.md --sec 2.6,2.7,3.1,3.3,6,7,8,9 --req ONB-070..076,ONB-077..080,ONB-050..057,ONB-060..063 --ops onboarding.ListClosures,onboarding.RequestClosure,onboarding.GetClosure,onboarding.CancelClosure,onboarding.GetMeasures,onboarding.LinkCustomer,onboarding.StartAssisted
