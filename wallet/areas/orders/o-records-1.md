@w /home/user/wt/w0-06
# ORDER: records, signals, telemetry, and permissions that widen an answer (W0-07.1 to .3). Side A
Worktree /home/user/wt/w0-06, workspace folder wallet/backend.
OWNS: new crates wallet/backend/kit/record and wallet/backend/kit/telemetry, wallet/backend/kit/{class,contract,request} (only additive, everything that exists stays green), the generator only for item 5, status rows of the listed requirements in wallet/docs/{security,quality}.md and contracts/proofs.md, new wallet/notes/w0-07.md. Do not edit modules.
The network itself (TLS, syslog, OTLP) stays behind traits; the tests use a receiver of their own. Libraries only from wallet/supply-chain/approved.toml.
DO all, one commit each:
1. Records (PRF-012, SCR-160): one call by which a part writes a record of a listed kind into its chain, with number, hash of the one before, mark of the instance; written in the transaction of what it records; handed to the watch in order, again after a fault, without a gap and without blocking the part. Every field has a class; a field without one does not compile or is refused; secrets and personal values have no way into a record.
2. The record of a refused and of a used pass and purpose for kit/request, so that a module needs one line.
3. Traces, metrics and logs (QLT-040 to 042, 046): one trace through all parts, names from a closed list, no personal data, bounded labels; a value of the types of kit/class can never be printed.
4. Signals (SCR-120 to 122): every signal of section 5 as a listed kind, with a test that causes each one; OCSF form; kept at least 72 h while the target is away and then delivered in order; two instances deliver each once or mark the repeat.
5. A permission that only widens an answer: a declaration can name further permissions next to the one that admits; the frame hands on which of them the signed session holds; without it the operation works and answers less. The three in wallet/notes/open-findings.md (`wallet.ops.view.protected`, `wallet.report.confidential`, `wallet.report.secret`) can then be declared by their modules; you only build the way and list the line that each module needs.
ATTACK in the tests: a record left out, changed, put in between or sent twice; a chain begun again after a restart; a watch that does not answer for hours; a part that writes so much that the disk fills; a secret, a card number or a name put into an error, a label, a trace or a field of another class; a trace ID from outside that joins two persons; a line break or control character that forges a second record in syslog; a widening permission that is not in the signed session, or named for an operation that does not declare it.
@note wallet/notes/w0-06.md
@pack contracts/proofs.md --sec 11,12 --req PRF-012
@pack security.md --sec 5 --req SCR-045,SCR-120..122,SCR-160,SCR-161
@pack quality.md --sec 3 --req QLT-040..042,QLT-046
@api wallet/backend/kit/request
@api wallet/backend/kit/class
@api wallet/backend/kit/contract
