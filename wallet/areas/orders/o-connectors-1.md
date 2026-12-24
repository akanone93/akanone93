@w /home/user/wt/w1-06
# ORDER: connectors: One way through four pieces; Requests with money and signed statements; Calls: storing, repeating, classes of answers; Calls: enquiry, final result, contradiction; Protection against slow and failing systems (W1-06.1, W1-06.2, W1-06.3, W1-06.4, W1-06.5). Side A
Worktree /home/user/wt/w1-06, branch work/w1-06, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/connectors*.proto, wallet/backend/modules/connectors, wallet/backend/fakes/connectors-fake, registers and samples of this module, migrations 0180 to 0189, wallet/docs/modules/connectors.md (status, "Decisions taken here"), wallet/notes/w1-06.md.
DO all, one commit each:
1. One way through four pieces (CNX-001..006).
2. Requests with money and signed statements (CNX-022..026).
3. Calls: storing, repeating, classes of answers (CNX-010..015).
4. Calls: enquiry, final result, contradiction (CNX-016..021).
5. Protection against slow and failing systems (CNX-030..039).
An outside system is a small simulator inside the tests; no address, key or name of a real one. Statements and permits are proven with the existing proofs library, and this module never signs a permit itself.
ATTACK in the tests: the same call with money sent twice, also after a stop at every step; an unknown answer treated as a no and sent again; an answer for another instruction, amount or account; a permit that is missing, old, used or for something else; an answer that comes after the final result; a system that answers slowly, never, with half an answer or with megabytes; one slow system that blocks the others; a secret in a log, an error or a stored answer.
@note wallet/docs/module-howto.md
@lines wallet/docs/interfaces-howto.md 1,200
@pack modules/connectors.md --sec 2.1,2.2,2.3,2.4,2.5,2.6,2.7,3.1,3.2,3.3,3.4,3.5,3.6,3.7,3.8,4.1,4.2,4.3,4.4,4.5,4.6 --req CNX-001..006,CNX-022..026,CNX-010..015,CNX-016..021,CNX-030..039 --ops connector.StoreCall,connector.CallDirect,connector.GetCall,connector.ListCalls,connector.OpenMessage,connector.Enquire,connector.CloseCall,connector.ListOpenItems,connector.DecideOpenItem,connector.ListRoutes,connector.ListConnectors,connector.GetHealth,connector.Pause,connector.Resume
@api wallet/proofs
