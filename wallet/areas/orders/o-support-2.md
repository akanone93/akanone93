@w /home/user/wt/w3-06
# ORDER: support: Assistant; Calls; Service state, closing and measures (W3-06.4, W3-06.5, W3-06.6). Side A
Worktree /home/user/wt/w3-06, branch work/w3-06, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/support*.proto, wallet/backend/modules/support, wallet/backend/fakes/support-fake, registers and samples of this module, migrations 0271 to 0274 (0270 may still be changed where a rule stands in it), wallet/docs/modules/support.md (status, "Decisions taken here"), wallet/notes/w3-06.md.
DO all, one commit each:
1. Assistant (SUP-025..027, SCR-116).
2. Calls (SUP-030..034).
3. Service state, closing and measures (SUP-080..090).
The interface, help, conversations and the desk are built and green: read the note first, do not build them again.
0. First, own commit, faults of the review, each with a test that goes red without the correction: a) the list of the conversations of one party gives a staff member with a conflict about this party nothing, as `may_see` does it for one conversation; b) the words that name a PIN, a password or a code stand in the program and only in English: they come from the settings or the help content, for each language, and a language without words refuses a staff text that asks for a number; if the documents name no place for them, keep the present rule and name it as a question.
`SCR-116` and every page of the app are not yours; the part of the server that they need is.
Every operation of the order is built in the real module and passes `suite::run`; what stays refused is only complaints, disputes, their notices, and what the document leaves open.
The assistant is off by default, only reads, never moves money, never sees a secret, and hands over to a person as the document says; without an answer of its connector a person takes over.
ATTACK in the tests: a caller who claims to be the institution with an old, used, foreign or guessed code; codes tried until one fits; a confirmation answered by another person, twice, or after its time; a staff member who asks for a confirmation without a call; a callback for a foreign number or many at once; an assistant answer with a link, a secret, an instruction from the text of a customer or data of another person; a notice without the second person or right; an instance that does not answer is never "all is well".
@note wallet/docs/module-howto.md
@note wallet/notes/w3-06.md
@api wallet/backend/modules/support
@pack modules/support.md --sec 2.4,2.7,3.4,4,6,8,9,10 --req SUP-025..027,SUP-030..034,SUP-080..090 --ops support.StartCall,support.RequestCallback,support.GetCallState,support.AnswerCallConfirmation,support.VerifyCaller,support.CheckCallCode,support.AskCallConfirmation,support.GetServiceState,support.GetMeasures,support.PublishNotice
