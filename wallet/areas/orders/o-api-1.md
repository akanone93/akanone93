@w /home/user/wt/w2-07
# ORDER: the part `api`, part 1: assertion of the platform, protections of an operation, sealed calls, key document, simulator of the gateway (W2-07.1 to .4). Side A
Worktree /home/user/wt/w2-07, branch work/w2-07, workspace folder wallet/backend. The part is a library with its decisions and one thin place for connections; no `main` yet (frame part 2).
OWNS: wallet/backend/parts/api (new; add `parts/*` to the members), wallet/backend/tools/gateway-sim (new, for tests only), wallet/platform.lock (new), wallet/docs/platform-integration.md (status, "Decisions taken here" if it has one), status rows of the listed requirements elsewhere, wallet/notes/w2-07.md (new, from TEMPLATE.md). kit/request and kit/contract are read; a small addition is allowed and named in the note. Nothing outside wallet/ is changed; the platform's folders and documents are read only.
DO all, one commit each:
1. Assertion (`PLT-001..004`): signature, type, issuer, audience, lifetime, `rh`, `org`/`app`/`env`; `jti` once, and without the store of used IDs every call that changes state is refused; key set from the published address behind a trait, kept at most 1 h, an unknown key ID asks again at most once a minute.
2. Protections (`PLT-005`, `PLT-082`): way, level, pass, evidence and channel come from the declaration of the operation (kit/contract); `api` refuses, and the acting part refuses again. A setting of the platform can only add. A test goes through every declared operation.
3. Sealed calls (`PLT-070`, `PLT-081`, `PLT-083`, `PLT-084`): form of §4.3 with the HPKE of `rustls` on aws-lc-rs, no cipher of our own; one refusal for every cause, in the same form and in the same time; an answer only with a key from the context of this call, also for an error.
4. Keys (`PLT-072`, `SCR-036` as far as the server side goes): channel key every 24 h, accepted 48 h, then destroyed in memory and store; key document signed by one of the two cell roots, with a number that only goes up, versions and methods in it; the root stands behind a trait and is never in this program.
5. Second address (`PLT-008`, `PLT-063`, `PLT-074`, server side): the same call by the other way counts once; reduced caps; a phone key whose last known level is older than 24 h is refused.
6. Simulator of the gateway (`PLT-062`) and contract suite (`PLT-060`, `PLT-061`, `VER-112`): valid, expired, altered and replayed assertions for every device and level; a test proves that no production program depends on it; the suite is written so that it also runs against the real platform (`platform.lock`); that run is not part of this order.
Connections (`PLT-080`): the rule for names, certificate life and TLS 1.3 on both sides as a checked configuration, with a test of a real connection on this machine and test certificates made in the test.
ATTACK in the tests: algorithm `none` or another one, a key of another purpose, an assertion for another cell, app or request; the same call twice at once on two instances; a clock 31 s off; a flood of unknown key IDs; a sealed call cut, lengthened, opened with the key of two days ago or with the nonce of another; differences of answer, length or time between causes of a refusal; a key document with a lower number, a weaker method or a signature of the wrong root; a taken-over `api` that uses the pass of a customer for another operation; a call without a protection that its declaration names.
@pack platform-integration.md --sec 2,3.1,3.2,4.1,4.2,4.3,4.4,4.5,4.6,13 --req PLT-001..005,PLT-008,PLT-060..063,PLT-070,PLT-072,PLT-074,PLT-080..084
@pack security.md --req SCR-036
@pack contracts/proofs.md --sec 2.4
@note wallet/notes/w0-06.md
@api wallet/backend/kit/request
@lines wallet/backend/kit/contract/src/operation.rs 1,120
