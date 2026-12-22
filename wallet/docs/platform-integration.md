# Connection with the Plugin Platform (`PLT`)

The contract between the wallet system and the plugin platform. Facts about the platform are taken from its specification (`docs/requirements.md`) and [ADR-0056](../../docs/adr/0056-secure-gateway-and-sca.md); where they change, this file changes in the same pull request.

## 1. Who does what

| Subject | Plugin platform | Wallet system |
|---|---|---|
| Screens and flows of a service | Compiles, signs, delivers and renders the plugins | Writes the plugins and owns their content |
| Device | Registers the device, holds its hardware key, checks integrity, reports an assurance level `AL0`–`AL3` | Decides which level each service needs |
| Customer sign-in | None, by design | Identity service and the package `wallet_identity` |
| Approval of a payment | Shows the summary, signs it with the payment key, verifies the signature and the single-use challenge | Creates the summary, compares it with the quote, decides |
| Calls from devices | Gateway: checks, rate limits, signed assertion | Trusts only the assertion |
| Logic on device or server | Runs sandboxed WebAssembly functions | Keeps all money decisions in its own backend; uses functions only for calculation and display |
| USSD | Renders the same plugins as text menus, talks to operators | Verifies the PIN, issues the session token, stores the user data of the channel |
| Staff sign-in, roles, approval policies | Engine and administration | Defines its permissions and the changes that need approval |
| Audit | Records work on plugins and releases | Records work on customers and money, in its own database |
| Release, rollout, kill switch of plugins | Yes | Feature switches for its own operations |

## 2. Mapping

| Wallet system | Platform |
|---|---|
| Institution | Organisation |
| Super-app of an institution | App |
| Environment `test`, `live` | Environments of class development or staging, and production |
| Service | Plugin |
| Interface of the wallet system | Upstreams `walletApi`, `walletIdentity`, `walletEvents`, registered per app and environment, reached with mutual TLS |
| Customer | `usr.sub` of the assertion, equal to the party ID |
| Staff member | User of the organisation |

## 3. Assertion

Each call arrives with the header `Plux-Assertion`, a JWT signed with ES256 and valid for 60 s. The wallet system reads:

| Claim | Use |
|---|---|
| `iss`, `aud`, `typ` = `plux-assertion+jwt` | Must be the expected installation, upstream and type |
| `sub` | Device ID |
| `org`, `app`, `env` | Select the institution and environment |
| `al` | Assurance level of the device |
| `jti`, `iat`, `exp` | One use only, within its lifetime |
| `rh` | Hash over method, path and body; compared with the request received |
| `usr` (`sub`, `iss`, `claims`) | The signed-in person, verified by the platform against the wallet system's public keys |
| `sca` (`cid`, `sh`) | A payment signature was verified; `sh` is the hash of the signed summary |

## 4. Approval of a transaction

```mermaid
sequenceDiagram
  participant P as Plugin page
  participant R as Platform runtime
  participant G as Gateway
  participant W as Wallet system
  P->>W: Quote
  W-->>P: quote with approval_summary {amount, currency, payee, summary}
  P->>R: submit with approval_summary
  R->>G: challenge request
  R->>R: show amount, payee, fee; biometric check; sign challenge and summary
  R->>G: call + signature
  G->>W: call + assertion with sca.sh
  W->>W: summary equals quote, hash equals sca.sh
```

- `amount`, `currency` and `payee` are the values shown in large type. `summary` is one line with movement type, fee, total, rate if any, and the quote ID, so that all of them are part of what is signed.
- The upstream registration maps the four fields to `/approval_summary/amount`, `/approval_summary/currency`, `/approval_summary/payee` and `/approval_summary/summary` of the request body.
- **Approval with a PIN** is the second method, for phones without biometrics and for customers who prefer it. The host package shows its own PIN screen with the same summary, encrypts PIN, summary hash and quote ID to the public key of the PIN service, and calls `movement.ApproveWithPin`. The gateway passes the message through and cannot read the PIN ([identity](modules/identity.md) §5).
- **Approval on USSD** uses the PIN on the operator's network and carries lower limits.
- **An approval that moves no money** (a new phone number, a higher own limit, a new approver) uses the same form: `amount` is `0`, `currency` is the institution's currency, `payee` is the thing that changes, and `summary` is the change in one line. The app first calls `identity.PrepareApproval`, which returns the summary written by the module that owns the operation.

## 5. The host package `wallet_identity`

A Flutter package added to the generated host app. It is the only part of the app that touches credentials.

| Task | Detail |
|---|---|
| Sign-in, first registration of a device, recovery | Native screens, marked secure, calling `walletIdentity` through the gateway |
| Auth delegate of the platform | Returns the current access token, renews it on refusal, forwards sign-out |
| PIN pad | Own screen with random or fixed key order; the PIN never enters the state of a plugin |
| User context of the platform | Sets a pseudonymous user ID and the attributes `roles`, `active_role`, `level`, `segment`, `language`, `features` for showing the right plugins |
| Push address | Registers the push token of the device with the wallet system |
| Switch of role | Asks for a token for another role or outlet, then resets the plugins' state |

## 6. Service plugins

- Plugins are stored as platform documents in `wallet/plugins/<plugin>/`, in the platform's Git layout, reviewed like code, and published with the platform's command-line tool through its approval and rollout process.
- Each plugin states the interface version it needs. At start the app reads `config.GetCapabilities` and hides what the server does not offer.
- Showing or hiding a plugin is convenience, not protection. Every right is checked on the server.
- A plugin page never holds a secret, a full card number or a PIN, and never computes an amount that is later charged.

## 7. USSD

The platform's USSD phase defines two delegates that the institution provides. The wallet system implements both.

| Delegate | Content |
|---|---|
| Sign-in | Receives the phone number confirmed by the operator and the PIN, checks both, and returns a short-lived token bound to the key of the USSD session, together with the user context |
| Storage | Stores what the app would keep on the phone (language, half-filled forms) per person and app, so that the platform holds no customer data |

## 8. Staff

- The staff member signs in once to the portal. The wallet system receives the session of the same web origin and asks the platform who it is, which organisation it acts for, which rights it has, and when it last confirmed its identity with a security key.
- The wallet system has one internal interface, `StaffIdentity`, for this. Its platform adapter is the only one allowed in `live`. A local adapter with fixed users exists for development and tests.
- Rights of the wallet system (`wallet.*`) are entries in the platform's permission catalogue ([CR-0003](../../coordination/requests/CR-0003-staff-permissions-and-assertion.md)).
- Changes that need a second person become approval requests in the platform's engine ([CR-0004](../../coordination/requests/CR-0004-external-approval-resources.md)). Decisions on individual customers and payments are made in the wallet system's own queues, with the same rule that preparer and approver differ, because they contain customer data.

## 9. Requirements

### 9.1 Calls from devices

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PLT-001` | The roles `api` and `identity` **MUST** accept a request only with a valid assertion: signature, type, issuer, audience, lifetime with at most 30 s clock difference, and the request hash `rh`. | S, C | High | SPEC |
| `PLT-002` | An assertion ID (`jti`) **MUST** be accepted once. If the store of used IDs is unavailable, then requests that change state **MUST** be refused. | S, F | High | SPEC |
| `PLT-003` | The signing keys of the assertion **MUST** be read from the platform's published key set, cached for at most 1 h, and refreshed at once when an unknown key ID appears, at most once per minute. | C, F | High | SPEC |
| `PLT-004` | The institution and environment **MUST** be derived from `org`, `app` and `env` through the registration in the directory. An unknown combination **MUST** be refused with `WLT-0003`. | S | High | SPEC |
| `PLT-005` | Every customer operation **MUST** name the assurance level it needs. The minimum for sign-in and money is `AL2`; an institution **MAY** allow `AL1` with the reduced limits of [pricing-limits](modules/pricing-limits.md). A lower level **MUST** be refused with `WLT-0015`. | S, E | High | SPEC |
| `PLT-006` | No operation for customers **MUST** be reachable without passing the gateway. A network test **MUST** prove that a direct call to `api` and `identity` is refused. | S | High | SPEC |
| `PLT-007` | Data sources of service plugins **MUST** use the route `plux`. A check in CI **MUST** refuse a plugin with a direct data source. | U | High | SPEC |
| `PLT-008` | An operation that moves money **MUST NOT** be marked `offlineCapable`. A payment is never queued on the phone and sent later. | U, E | High | SPEC |

### 9.2 Approval

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PLT-010` | The approval summary **MUST** be created by the server as part of the quote. The page **MUST** show and submit it unchanged. | C, E | High | SPEC |
| `PLT-011` | When an operation needs approval, the wallet system **MUST** compare the submitted summary with the stored quote byte by byte and the hash with `sca.sh`. If either differs, then it **MUST** refuse with `WLT-0012`, record a security event and move no money. | S | High | SPEC |
| `PLT-012` | An approval **MUST** be bound to one quote, one party and one device, and **MUST** be used once. | S, P | High | SPEC |
| `PLT-013` | Upstream operations that carry a transaction mapping **MUST** be registered from a file in the repository, and a test **MUST** compare that file with the running platform. | C | High | SPEC |

### 9.3 Sign-in and context

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PLT-020` | The identity service **MUST** publish its public keys in the form the platform needs to verify user tokens, with at least two keys during a change of keys. | C, F | High | SPEC |
| `PLT-021` | The wallet system **MUST** check on every request that the session named in the token is still active. A session ended by the customer, staff or a risk decision **MUST** stop working within 5 s, whatever the lifetime of the tokens. | S, I | High | SPEC |
| `PLT-022` | The user context given to the platform **MUST** contain only the attributes of §5. The user ID in it **MUST** be a keyed hash, different for each app. | U, S | High | SPEC |
| `PLT-023` | When the person signs out, changes role or is replaced by another person, the package **MUST** clear the state, cache and stored data of all plugins before the next page is shown. | E, S | High | SPEC |
| `PLT-024` | `wallet_identity` **MUST** be the only package in the app that receives a PIN, a recovery secret or a token. A test **MUST** search the state, logs and traffic of the plugins for the PIN used in the test and find nothing. | S, E | High | SPEC |

### 9.4 Plugins

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PLT-030` | Service plugins **MUST** be complete platform documents in `wallet/plugins/` that compile with the pinned platform version without errors or accessibility warnings. | U | Medium | SPEC |
| `PLT-031` | Each plugin **MUST** declare the minimum interface version. If the server is older, then the app **MUST** keep the previous plugin version and **MUST NOT** show a broken page. | C, E | Medium | SPEC |
| `PLT-032` | Pages that show card details, identity documents, recovery or approval **MUST** be marked `secure`. Receipts **MUST NOT** be, so that customers can keep a picture. | U, E | Medium | SPEC |
| `PLT-033` | Fields with personal data or balances **MUST** be marked `sensitive` in the plugin documents. | U | High | SPEC |
| `PLT-034` | Every page **MUST** define its loading, empty, error, offline and not-allowed states. | U, E | Medium | SPEC |
| `PLT-035` | Switching a service off in the wallet system **MUST** take effect on the server within 10 s and in the app at the next refresh of capabilities, at most 15 min later, without a new release. | I, E | Medium | SPEC |

### 9.5 USSD

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PLT-040` | The wallet system **MUST** implement the sign-in delegate in two steps. `Start` recognises the phone number given by the operator and returns a token that allows the menu and public information only. `Verify` checks the PIN for private pages of the session, or for one action together with the hash of its summary. The PIN **MUST** be checked by the PIN service, never stored outside it, and never logged. | C, S | High | SPEC |
| `PLT-041` | The token for a USSD session **MUST** be bound to the session key given by the platform, live no longer than the session, and carry the channel `ussd`, which selects the USSD limits. | C, S | High | SPEC |
| `PLT-042` | The wallet system **MUST** implement the storage delegate with versions for concurrent changes, encryption, a size limit per person, and the retention rules of [consent](modules/consent.md). | C, S | Medium | SPEC |
| `PLT-043` | While the USSD phase of the platform is not released, both delegates **MUST** be verified with a simulator of the platform's side. | C | Medium | SPEC |

### 9.6 Staff

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PLT-050` | Every staff request **MUST** be tied to a session confirmed by the platform. A confirmation **MUST NOT** be reused for longer than 30 s. | S, I | High | SPEC |
| `PLT-051` | A change of a person's rights or the end of a session **MUST** take effect in the wallet system within 30 s. | I | High | SPEC |
| `PLT-052` | Operations marked in [operations](modules/operations.md) as critical **MUST** require a fresh confirmation with a security key, not older than `ops.stepUpLifetime`. | S, E | High | SPEC |
| `PLT-053` | If the platform cannot confirm a session, then the wallet system **MUST** refuse staff operations. It **MUST NOT** fall back to a local account. | F, S | High | SPEC |
| `PLT-054` | The local adapters for staff identity and approvals **MUST** refuse to start in `live`. | S | High | SPEC |

### 9.7 Working together

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PLT-060` | A contract suite **MUST** run the wallet system against the pinned version of the platform server and check assertion, token exchange, transaction approval, streams, staff check and approvals. | C, E | High | SPEC |
| `PLT-061` | The pinned platform version **MUST** be written in one file. Raising it **MUST** run the contract suite and the end-to-end suite. | C | Medium | SPEC |
| `PLT-062` | A simulator of the gateway **MUST** exist for tests, able to create valid, expired, altered and replayed assertions for any device, person and level. It **MUST NOT** be part of a production image. | C, S | High | SPEC |
| `PLT-063` | When the wallet system cannot be reached, plugin pages **MUST** show the last known values with their time and **MUST** disable actions that move money. | E, F | Medium | SPEC |

## 10. Requests to the platform

| Request | Needed for | Until then |
|---|---|---|
| [CR-0001](../../coordination/requests/CR-0001-register-wallet-component.md) Register the component | Repository documents | `wallet/` documents stand alone |
| [CR-0002](../../coordination/requests/CR-0002-traceability-scope.md) Trace tool skips `wallet/` | Checks of the platform stay green | Wallet tests are not merged to `main` |
| [CR-0003](../../coordination/requests/CR-0003-staff-permissions-and-assertion.md) Permissions `wallet.*` and a staff token for the wallet system | Staff work in `live` | Session check through existing calls; local adapter in tests |
| [CR-0004](../../coordination/requests/CR-0004-external-approval-resources.md) Approval requests from other services | Approvals in `live` | Local adapter in tests |
| [CR-0005](../../coordination/requests/CR-0005-portal-shell-and-look.md) Switch between workspaces; Studio in the portal standard | One portal | Operations portal works alone |
| [CR-0006](../../coordination/requests/CR-0006-payments-phase-scope.md) Scope of the payments phase | No double work | Wallet system builds its own movements; no use of `startPayment` |
| [CR-0007](../../coordination/requests/CR-0007-ussd-delegates.md) Delegate contracts of USSD | USSD | Simulator |
| [CR-0008](../../coordination/requests/CR-0008-mini-app-host-hooks.md) Hooks for mini apps | Marketplace | Marketplace built against a simulator |
