@w /home/user/wt/w3-06
# ORDER: support: Help articles; Conversations: writing, files, hours; Conversations: staff, hand-over, outside desk (W3-06.1, W3-06.2, W3-06.3). Side A
Worktree /home/user/wt/w3-06, branch work/w3-06, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/support*.proto, wallet/backend/modules/support, wallet/backend/fakes/support-fake, registers and samples of this module, migrations 0270 to 0274, wallet/docs/modules/support.md (status, "Decisions taken here"), wallet/notes/w3-06.md.
DO all, one commit each:
1. Help articles (SUP-001..006).
2. Conversations: writing, files, hours (SUP-010..015).
3. Conversations: staff, hand-over, outside desk (SUP-016..021).
0. First, own commit: the interface of the WHOLE module (both halves, sections 6 to 10) after wallet/docs/interfaces-howto.md: `support.proto`, `support_events.proto`, samples, `cases.json`, both crates with `python3 wallet/scripts/orders/new-module.py`, fake green. The document alone says who calls and with which approval; what it does not settle is refused and named as a question.
Then parts 1 to 3 in the real module. Operations of later orders (calls, complaints, disputes, notices, measures) are refused by the real module and listed by name in the note; the database holds only the tables of these parts.
What other modules answer comes through one trait of ports that refuses until it is joined; an absent answer is never a yes. Files are never served before the scanner has said clean.
Texts of a conversation, names and files are personal data: sealed at rest like in `messages`, never in a log, an error or an event.
`suite::run` against the real module for the built operations, as wallet/backend/modules/wallets/tests/server/interface.rs does it.
ATTACK in the tests: a person reads, writes or solves the conversation of another; a staff member without the right or for the own case; a file with a wrong type, too large, unscanned or infected; the same message sent twice or at the same moment; a flood of conversations; a text that asks for a PIN or code; a hand-over during an answer; a message into a solved or closed conversation.
@note wallet/docs/interfaces-howto.md
@note wallet/docs/module-howto.md
@pack modules/support.md --sec 1,2.1,2.2,2.3,2.4,2.5,2.6,2.7,3.1,4,6,7,8,9,10 --req SUP-001..006,SUP-010..015,SUP-016..021 --ops support.SearchHelp,support.GetArticle,support.RateArticle,support.StartConversation,support.SendMessage,support.UploadFile,support.SolveConversation,support.ListConversations,support.GetConversation,support.AnswerQuestion,support.ListCases,support.ReplyConversation,support.HandOver,support.MarkQuality
