@w /home/user/wt/w0-06
# ORDER: the frame of every program: call table, declarations, passes and purposes, objects, counters (W0-06.2 to .6). Side A
Worktree /home/user/wt/w0-06, workspace folder wallet/backend.
OWNS: new crate wallet/backend/kit/request, wallet/backend/kit/contract (only additive, everything that exists stays green), the generator only where the call table needs it, status rows of the listed requirements in wallet/docs/{architecture,security,quality}.md and contracts/proofs.md, wallet/notes/w0-06.md. Rows that a module holds itself are not yours.
The network itself (TLS, HTTP) stays behind traits in this order; libraries only from wallet/supply-chain/approved.toml.
DO all, one commit each:
1. Call table (ARC-004, ARC-084, SCR-041): generated from module-map.md; who may call which operation; a test fails on a difference or a cycle; a caller is what its certificate names, never what the message says; the lifetime of the certificate is at most 1 h.
2. Passes (PRF-016, ARC-087), the most urgent part: a crate function that every module uses. It checks the session token (`wallet-session`, `wallet-staff-session`), the signature of the phone or browser key, operation, hash of the content, at most 60 s, a nonce not seen before by the first part that changes something; on USSD the assertion of the platform. A part that is called on behalf of the person checks the SAME pass again itself and that its own operation belongs to the operation of the pass by the call table. The result is a value that only this check can make and that carries person, role, for whom, session and way of sign-in; a party ID that another part names is never accepted. Then `Call`/`Admitted` accept such a passed-on person for a caller `system` whose row says `session`; without it `WLT-0003`. The rows themselves are not yours to change.
3. Purposes (ARC-088): a call without a person names a purpose of its module; only the registered fields, counted, refused above the rate.
4. Declarations (ARC-005, 009, 031 to 033, 036, 058), input, output and rights to objects (SCR-050 to 053, 055): size and depth before reading, unknown fields refused, an object of somebody else answers as one that does not exist.
5. Counters, reserves and floods (SCR-056, 140 to 142, QLT-023, 024): cheap checks first, places reserved for what is urgent, limits from the settings.
ATTACK in the tests: a pass for another operation, content, person, phone or cell; 61 s old or from the future; used twice at the same moment in two programs; a module that names a party without a pass, or keeps a pass for a later call; a session that has ended; a certificate of another part; a purpose with one field more; one caller that takes all places; time that tells whether an object exists.
@pack contracts/proofs.md --sec 2.4,2.5,11 --req PRF-016
@pack architecture.md --sec 11 --req ARC-004,ARC-005,ARC-009,ARC-031..033,ARC-036,ARC-058,ARC-084,ARC-087,ARC-088
@pack security.md --req SCR-041,SCR-050..053,SCR-055,SCR-056,SCR-140..142
@pack quality.md --req QLT-023,QLT-024
@api wallet/backend/kit/contract
@api wallet/proofs
