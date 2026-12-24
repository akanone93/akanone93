@w /home/user/wt/w1-06
# ORDER: connectors: Callbacks; Files and foreign data; External codes, records and personal data; Credentials and addresses; Several connectors of one type (W1-06.6, W1-06.7, W1-06.8, W1-06.9, W1-06.12). Side A
Worktree /home/user/wt/w1-06, branch work/w1-06, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/connectors*.proto, wallet/backend/modules/connectors, wallet/backend/fakes/connectors-fake, registers and samples of this module, migrations 0180 to 0189, wallet/docs/modules/connectors.md (status, "Decisions taken here"), wallet/notes/w1-06.md.
DO all, one commit each:
1. Callbacks (CNX-040..047).
2. Files and foreign data (CNX-050..059).
3. External codes, records and personal data (CNX-060, CNX-061, CNX-080..085).
4. Credentials and addresses (CNX-070..077).
5. Several connectors of one type (CNX-110..112).
FIRST, own commit, what the last part left out (see the note): slow start of the probe, `degraded` for a slow system and `hours`, the lift of a stop (only signed, through the receiving side of the watch if it exists in wallet/proofs, otherwise kept refused), telling program and gate of a stop, the list of handed-over calls older than 24 h, `RepeatHandOver`, a test for CNX-017. LAST, own commit: `suite::run` against the real module.
An outside system is a small simulator inside the tests; no address, key or name of a real one. A credential is reached through a trait; it never appears in an answer, log, error or event.
ATTACK in the tests: a callback without or with a false signature, old, repeated, for another connector, with money that no call explains, or of many megabytes; the answer to a callback sent before it is stored; a file with a wrong sum, cut off, twice, with another name or a path that leaves the folder, a packed file that grows without end; a foreign text that reaches a page or a log unescaped; an address that points inside the own network or changes after the check; a credential used after its end or by another connector; two connectors of one type where a payment is sent through the second after an unknown answer of the first.
@note wallet/docs/module-howto.md
@note wallet/notes/w1-06.md
@api wallet/backend/modules/connectors
@api wallet/proofs
@pack modules/connectors.md --sec 2.1,2.2,2.3,2.4,2.5,2.6,2.7,3.1,3.2,3.3,3.4,3.5,3.6,3.7,3.8,4.1,4.2,4.3,4.4,4.5,4.6,4 --req CNX-040..047,CNX-050..059,CNX-060,CNX-061,CNX-080..085,CNX-070..077,CNX-110..112 --ops connector.ReceiveCallback,connector.RepeatHandOver,connector.ListFiles,connector.GetFile,connector.AddFile,connector.PutTarget,connector.TestTarget,connector.RemoveTarget,connector.GetTarget,connector.Deliver,connector.RotateCredential
