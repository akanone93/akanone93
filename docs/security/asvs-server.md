# ASVS 5.0 L2 and API Security Top 10 — Plux Server

The server half of `SEC-109`, checked at the end of P2. Each row names the control, how
Plux meets it, and the evidence. Studio's half (browser controls) is
[asvs-studio.md](asvs-studio.md) (P11); `SEC-109` stays `WIP` until its gaps are closed. Evidence is a test, a CI check or a configuration file
in this repository; "P6" and "P11" mark controls that belong to a later phase.

## OWASP ASVS 5.0, level 2 — by chapter

| Chapter | Control area | How Plux meets it | Evidence |
|---|---|---|---|
| V1 Encoding and sanitisation | Output encoding, injection | All SQL through `sqlc`-generated, parameterised queries; responses are protobuf or JSON produced by the Connect codecs; no server-side templates | `internal/storage`, `.golangci.yml` (gosec) |
| V2 Validation and business logic | Input validation, anti-automation | Request, JSON depth, string and list limits from the registry (`SEC-104`, `LIM-001`); documents validated against JSON Schema and the compiler before publish; rate limits per address, account and device | `internal/api` limit tests, `internal/compiler` tests |
| V3 Web frontend security | Cookies, CSRF, CSP | `__Host-` cookies, `Secure`, `HttpOnly`, `SameSite=Strict`; CSRF token per session. Nonce CSP and Trusted Types are Studio's (P11) | `internal/api` edge tests, `internal/config` tests |
| V4 API and web service | HTTP methods, content types, GraphQL/WS | ConnectRPC only accepts POST for mutations and declared content types; no GraphQL; streams bounded by the same limits as unary calls | `internal/api` interceptor tests |
| V5 File handling | Uploads, storage, download | Types sniffed from bytes; metadata stripped; dotLottie paths, entry counts and expanded size checked; optional ClamAV scan; objects stored by hash and never executed | `internal/compiler/media` tests, `FuzzMedia` |
| V6 Authentication | Passwords, MFA, lockout | Argon2id; invitation-only accounts; decoy hash; throttling; TOTP (single use per step) and WebAuthn factors; second factor required for sensitive capabilities (`SEC-100`) | `internal/auth` tests |
| V7 Session management | Session lifecycle | Opaque server-side sessions with an absolute expiry (`auth.studio.sessionTTL`, 12 h by default), ended on sign-out; a password change ends every other session. Idle expiry arrives with Studio (P11) | `internal/auth` session tests |
| V8 Authorisation | Access control | Deny by default; RBAC per procedure; per-app grants; PostgreSQL row-level security for every tenant table (`SRV-020`, `SEC-102`) | `internal/api`, `internal/tenancy`, `internal/storage` integration tests |
| V9 Self-contained tokens | JWT and similar | OIDC ID tokens and CI federation tokens verified (algorithm pinned, issuer, audience, expiry, nonce); Plux's own tokens are opaque and stored as hashes | `internal/auth` OIDC and federation tests |
| V10 OAuth and OIDC | Client flows | Authorization code with PKCE, nonce and one-time hashed state; RFC 8628 device grant with `slow_down` | `internal/auth` tests |
| V11 Cryptography | Algorithms, keys, randomness | Ed25519 signatures; AES-GCM envelope sealing bound to the row (`SEC-106`); `crypto/rand` only; only `signing/` touches private keys; the api role cannot sign | `internal/signing` tests (`SEC-120`) |
| V12 Secure communication | TLS | TLS terminated in front of the server (Compose: localhost only; production: load balancer or ingress); outbound calls use TLS with system roots | `deploy/compose/compose.yaml`, `internal/httpx` |
| V13 Configuration | Secrets, dependencies, hardening | Strict configuration refusing unknown keys and unsafe values; secrets only from the environment; allowlisted and vulnerability-scanned dependencies (`govulncheck`); distroless non-root images (`SEC-108`) | `internal/config` tests, CI `go-vuln`, `backend/Dockerfile` |
| V14 Data protection | Sensitive data | Redacting logger, fixed metric labels, sensitive-looking telemetry fields refused, secrets never returned after creation, retention sweeps | `internal/observability`, `internal/telemetry`, `internal/tenancy` tests |
| V15 Secure coding and architecture | Dependencies, SSRF, concurrency | Layering rules (spec §6.7); SSRF-safe client (`SEC-105`); `-race` in CI; fuzz targets for every parser | CI `go-test-race`, nightly fuzz |
| V16 Logging and error handling | Security events, errors | Append-only audit chain (`SEC-140`); errors mapped to stable codes, internal failures reported only as an incident ID (`SRV-006`) | `internal/audit`, `internal/api` tests |
| V17 WebRTC | — | Not used | — |

## OWASP API Security Top 10 (2023)

| Risk | How Plux addresses it | Evidence |
|---|---|---|
| API1 Broken object-level authorisation | Row-level security scopes every query to the caller's organisation; resource IDs are checked against per-app grants | `internal/storage` RLS tests, `internal/tenancy` tests |
| API2 Broken authentication | See V6, V7, V9, V10; device tokens limited to the device procedures | `internal/auth`, `internal/device` tests |
| API3 Broken object-property-level authorisation | Read masks and explicit response messages; secrets never returned; the environment's signing key cannot be chosen by the caller | `internal/api` read-mask tests |
| API4 Unrestricted resource consumption | Registry limits on size, count and rate; page size capped (`api.pageSize`); bounded decompression and transcoding | `internal/api`, `delta`, `media` tests |
| API5 Broken function-level authorisation | Every procedure declares its permission; the interceptor refuses before the handler runs | `internal/api` authorisation tests |
| API6 Unrestricted access to sensitive business flows | Publish, approval, key and member changes need their permissions and a second factor (`auth.studio.mfaRequiredFor`, which must keep those four); rate limits on sign-in and device registration | `internal/release`, `internal/auth` tests |
| API7 Server-side request forgery | SSRF-safe client for every outbound call (`SEC-105`) | `internal/httpx` tests |
| API8 Security misconfiguration | Secure defaults; strict configuration; unsafe settings warn; the file signer refuses production | `internal/config`, `internal/signing` tests |
| API9 Improper inventory management | One versioned contract (`proto/plux/v1`) with `buf breaking` in CI; OpenAPI generated from it | CI "API contract" job |
| API10 Unsafe consumption of APIs | Responses from OIDC providers, CI issuers and the scanner are size-limited and validated before use | `internal/auth`, `internal/httpx` tests |

## P17 — USSD and text channels

The controls of [the plan](../plans/pre-12-full-ussd.md) §7.2. Each evidence cell names test functions under `backend/`; some of them need a test database.

| Chapter | Control | How Plux meets it | Evidence |
|---|---|---|---|
| V14, V16 | PIN never stored or logged | The PIN stays in memory; logs, metric labels, the session cache, audit records, errors, telemetry and traces hold neither it nor what identifies the caller, and no database row holds it | `internal/ussd/identity/session`: `TestNothingSecretIsWritten_USSD_021`; `internal/ussd/sessions`: `TestThePINOfAPush_USSD_029`, `TestSignIn_USSD_020`; `internal/textchan`: `TestNothingSecretIsKept_CHN_012`; `internal/ussd/telemetry`: `TestNoNumberPINOrTypedTextIsKept_CHN_022_USSD_038`; `internal/server`: `TestPluxBankOnUSSD_X1` for every database row and every span of whole sessions, `TestSpanTextHoldsEveryPlace_SEC_092` |
| V11 | PIN envelope | The PIN is sealed to the institution's key and bound to the app, environment, session, nonce and transaction | `internal/ussd/identity/pinenv`: `TestVectors_USSD_021`, `TestAlteredEnvelope_USSD_021` |
| V6 | Lockout | Attempts are counted per number and app, shared by parallel sessions; a lock ends on time | `internal/ussd/identity/session`: `TestParallelSessionsShareTheAttempts_USSD_023`, `TestLockEndsOnTime_USSD_023`, `TestNoCacheNoPIN_USSD_023` |
| V6, V2 | SIM-swap policy | A recent swap refuses a sensitive action; an unknown state is allowed, limited or refused by setting | `internal/ussd/identity/session`: `TestSIMSwapRule_USSD_024` |
| V8 | Exceptions and their approval | A channel or guard opens only by an approved exception with named factors, a reason and an end; an organisation may require more approvers | `internal/ussd/identity/registry`: `TestExceptionRules_USSD_026`, `TestExceptionPolicies_USSD_026`; `internal/ussd/identity/session`: `TestAdmit_USSD_026`; `internal/gateway`: `TestExceptions_USSD_026` |
| V6, V2 | USSD strong customer authentication with dynamic linking | The institution approves the amount and payee it read; a changed amount, payee, challenge or session is refused | `internal/gateway`: `TestTransactionOfATextSession_USSD_027`; `internal/ussd/identity/delegate/delegatetest`: `TestApprovesWhatItRead_USSD_027` |
| V6 | Push PIN window | A pushed session asks for the PIN only within the window after the person's own action | `internal/ussd/push`: `TestPINWindow_USSD_029`; `internal/ussd/sessions`: `TestThePINOfAPush_USSD_029` |
| V11, V14 | Confidential bundles to a runtime | The content key is wrapped for one runtime, app, environment and release | `internal/ussd/release`: `TestConfidentialRelease_USSD_033` |
| V11, V8 | Revocation and key rotation | A revocation is final and drops the runtime's keys and releases; rotated runtime keys end after an overlap; channel keys rotate | `internal/runtimes`: `TestRevoke_USSD_031`, `TestRotate_Overlap_USSD_031`, `TestRotateChannelKey_USSD_033`; `internal/ussd/release`: `TestRefusalDropsEverything_USSD_033` |
| V4, V12 | Gateway authentication and trust in the number | Only a configured adapter is reachable; a request proves its sender before anything of it is read, so a number is taken only from an authenticated gateway | `internal/ussd`: `TestGateways_USSD_001`; `internal/ussd/adapter/httpgw`: `TestAuthentication_USSD_011`; `internal/ussd/adapter/africastalking`: `TestCallbacks_USSD_011`; `internal/server`: `TestUSSDGatewayTLS_USSD_011` |
| V7, V11 | Session encryption in Valkey | Session records are encrypted with the app's key; a changed or moved record ends the session | `internal/textchan`: `TestSealedRecord_CHN_012`, `TestNothingSecretIsKept_CHN_012` |
| V2 | Abuse limits | Limits on sessions per number, requests per code and sessions per instance | `internal/ussd/sessions`: `TestTooManySessionsOfANumber_USSD_040`, `TestTooManyRequestsOfACode_USSD_040`, `TestAnInstanceIsFull_USSD_040`; `internal/ussd/ussdbench`: `TestAFloodOfDials_USSD_040` |
| V12 | Mutual-TLS port between the roles | The internal listener serves only callers with a certificate of the installation's authority, over TLS 1.3, and the runtime services are not on the public listener | `internal/server`: `TestInternalListenerRequiresMutualTLS`, `TestRuntimeSyncIsInternal_USSD_034`; `internal/httpx`: `TestInternalTLSRequiresAClientCertificateOfTheCA` |
