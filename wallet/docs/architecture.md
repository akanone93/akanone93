# Architecture (`ARC`)

How the wallet system is built, where each thing runs, and the rules between the parts. Reasons are recorded in [adr/](adr/README.md).

## 1. Context

```mermaid
flowchart LR
  subgraph People
    C[Customer, agent, merchant, business user]
    B[Company in a browser]
    S[Bank staff]
  end
  subgraph Plugin platform
    A[Super-app host + plugins]
    U[USSD channel]
    G[Gateway: device key, integrity, payment signature]
    ST[Studio, staff sign-in, roles, approvals]
  end
  subgraph Wallet system
    W[wallet-server]
    D[(core and vault databases)]
    K[Key service / HSM]
  end
  subgraph Outside
    CB[Bank core or bank wallet]
    N[Payment networks, card processor]
    X[Identity, screening, bureau, billers, messages]
  end
  C --> A --> G
  C --> U --> G
  G -- signed assertion --> W
  S --> ST
  S -- Operations portal --> W
  W -- staff check, approvals --> ST
  B -- Business portal --> W
  W --> D
  W --> K
  W <--> CB
  W <--> N
  W <--> X
```

## 2. Roles of `wallet-server`

One program, one image, several roles chosen by configuration. A small installation runs all roles in one process; a large one scales each role alone ([ADR W-0002](adr/w-0002-modular-monolith-roles.md)).

| Role | Runs | May reach | Exposed to |
|---|---|---|---|
| `api` | Operations for customers, agents, merchants and business users that arrive through the platform gateway | `core`; `vault` only through the parties interface | The gateway only |
| `identity` | Sign-in, PIN, devices, tokens, recovery, USSD sign-in delegate | `vault`, key service | The gateway and the platform's USSD role; its public keys are published |
| `engine` | Movement steps, schedules, day closing, settlement, reconciliation, event delivery | `core`; `vault` only through the parties interface; key service for ledger seals | Nobody |
| `connector` | Calls to external systems and callbacks from them | Its own schema `connector` and its credentials. No ledger, no customer data beyond the message being sent | Callback address, external systems |
| `portal` | Operations portal: static files and staff operations | `core`; `vault` by permission | Staff network |
| `business` | Business portal: static files and operations of companies and merchants; partner interface | `core`; `vault` through the parties interface | Public, behind the ingress |
| `worker` | Documents, statements, exports, retention, insights, migration jobs | `core`, `vault` by job type, object storage | Nobody |

## 3. Data stores

| Store | Holds | Notes |
|---|---|---|
| PostgreSQL database `core`, one per institution | Ledger, movements, wallets, products, agents, merchants, cases, configuration | One schema and one database role per module. No names, phone numbers, identity numbers or document images |
| PostgreSQL database `vault`, one per institution | Persons and organisations, identity numbers, contact data, credentials, devices, consents, document index | Sensitive columns encrypted with the institution's key; look-ups through keyed hashes |
| PostgreSQL database `directory`, one per installation | List of institutions, their state, database and key references | No customer data, no money |
| Object storage | Identity documents, statements, letters, import and export files | Encrypted per object; key wrapped by the institution's key |
| Cache (Valkey) | Rate counters, short-lived read copies | Can be emptied at any time without loss or error |
| Key service (HSM, cloud key service or vault) | Token, seal, assertion and envelope keys; PIN keys | Keys never leave it |

Other modules refer to a person only by the opaque party ID. Deleting a person in `vault` therefore leaves the ledger complete and free of personal data ([ADR W-0003](adr/w-0003-database-pair-per-institution.md)).

## 4. Module layers

```mermaid
flowchart TB
  subgraph Services
    ONB[onboarding] ~~~ ACC[accounts] ~~~ TRF[transfers] ~~~ PMT[payments] ~~~ CRD[cards] ~~~ LND[lending] ~~~ SAV[savings]
    AGT[agents] ~~~ MER[merchants] ~~~ BUS[business] ~~~ MKT[marketplace]
    INS[insights] ~~~ SUP[support] ~~~ TRS[trust] ~~~ OPS[operations] ~~~ RPT[reporting] ~~~ MIG[migration]
  end
  subgraph Foundations
    MOV[movement] ~~~ PRL[pricing-limits] ~~~ STL[settlement] ~~~ RSK[risk] ~~~ MSG[messages]
    PTY[parties] ~~~ IDN[identity] ~~~ CNS[consent]
  end
  subgraph Base
    WAL[wallets] --> LED[ledger]
    CFG[configuration] ~~~ CNX[connectors]
  end
  Services --> Foundations --> Base
```

A module may call modules in its own layer or below. The full table is in [module-map.md](module-map.md). Upward communication happens only through events.

## 5. Request paths

### 5.1 A customer payment

```mermaid
sequenceDiagram
  participant P as Plugin page
  participant G as Platform gateway
  participant A as api
  participant M as movement
  participant L as ledger
  participant X as connector
  P->>G: quote request (device key)
  G->>A: request + signed assertion
  A->>M: Quote (fees, rate, limits, payee check)
  M-->>P: quote, canonical summary, approval level
  P->>P: customer sees amount, fee, payee and approves
  P->>G: submit + signature over the summary
  G->>G: verify signature and single-use challenge
  G->>A: submit + assertion with proof of approval
  A->>M: Submit (idempotency key, quote)
  M->>M: compare approved summary with quote; limits; risk
  alt inside the wallet system
    M->>L: post journal in the same transaction as the final state
    M-->>P: completed
  else through a network
    M->>L: hold funds
    M->>X: send instruction
    M-->>P: pending
    X-->>M: outcome (answer, callback or enquiry)
    M->>L: post or release
    M-->>P: event and message
  end
```

### 5.2 Other paths

| Path | Steps |
|---|---|
| Read | Gateway → `api` → module query → read replica, or the primary database when the customer has just changed something |
| Live update | The app keeps one event stream through the gateway; `api` sends the changes of that customer; when the app is closed a push message is sent instead |
| Staff action | Portal → `portal` role → staff check with the platform → permission → module → audit entry. Sensitive changes become an approval request first |
| Callback from outside | `connector` role verifies the sender, stores the message once, and hands a typed result to the engine, which accepts it only if the movement's state allows it |
| Event | Written in the same transaction as the change (outbox), delivered at least once, handled once by each subscriber |

## 6. Consistency

- All money state of one institution lives in one primary database. A movement inside the wallet system is one database transaction.
- Work that crosses a network is a sequence of recorded steps. Each step can be repeated without a second effect, and the engine continues from the last recorded step after a crash.
- Reports and history may be up to 5 s behind. A customer always sees the effect of their own last action.

## 7. Requirements

### 7.1 Structure

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ARC-001` | The backend **MUST** be one Go module in `wallet/backend` that builds one program `wallet-server`; the roles of §2 **MUST** be selected by configuration, and any combination **MUST** start and run. | I, E | Medium | SPEC |
| `ARC-002` | A process **MUST** construct only the dependencies of its roles. A process without the role `identity` or `engine` **MUST NOT** hold a signing client, and a process with only the role `connector` **MUST NOT** hold a `core` or `vault` connection outside the schema `connector`. | U, S | High | SPEC |
| `ARC-003` | A module **MUST** read and write only its own database schema. Each schema **MUST** have its own database role without rights on other schemas, and an import-boundary test **MUST** fail the build when a package imports another module's storage. | I, S | High | SPEC |
| `ARC-004` | The dependencies between modules **MUST** match [module-map.md](module-map.md); a test **MUST** compare the package imports with that table and fail on a difference or a cycle. | U | Medium | SPEC |
| `ARC-005` | Transport handlers **MUST** only authenticate, authorise, translate and delegate. Business rules **MUST** live in module packages that have no dependency on HTTP or ConnectRPC. | U, R | Medium | SPEC |
| `ARC-006` | Code in `wallet/` **MUST** use the plugin platform only through its published network contracts, packages and documents. No file outside `wallet/` **MUST** import from `wallet/`. | U | High | SPEC |
| `ARC-007` | Every interface to a caller outside the process **MUST** be defined in Protocol Buffers under `wallet/proto/` and served with ConnectRPC, which also answers plain HTTP with JSON. | C | Medium | SPEC |
| `ARC-008` | Generated code **MUST** be committed, never edited by hand, and checked for differences in CI. | U | Low | SPEC |

### 7.2 Institutions

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ARC-010` | Every institution **MUST** have its own `core` and `vault` databases, encryption keys, object-storage prefix and configuration. | I, S | High | SPEC |
| `ARC-011` | The institution of a request **MUST** be taken only from a verified source: the platform's signed assertion, the staff session, the verified business session, the partner's credential or the connector's registered callback address. A value sent by the caller **MUST NOT** select an institution. | S | High | SPEC |
| `ARC-012` | A database connection **MUST** belong to exactly one institution for its lifetime. A request handled with a connection of another institution **MUST** be impossible by type, and a test **MUST** attempt access across institutions for every operation and expect a refusal. | S | High | SPEC |
| `ARC-013` | Creating, suspending and closing an institution **MUST** be operations of `walletctl` and the installation administrator, and **MUST** need no restart of running processes. | I | Medium | SPEC |
| `ARC-014` | When the databases of one institution are unavailable, requests of the other institutions **MUST** continue within their latency targets. | F, L | High | SPEC |
| `ARC-015` | Backup, restore, schema migration, export and deletion **MUST** be possible for one institution without affecting another. | I, F | High | SPEC |
| `ARC-016` | Each institution **MUST** have the environments `test` and `live`, with separate databases, keys, connectors and platform environments. Data **MUST NOT** move from `live` to `test`. | I, S | High | SPEC |

### 7.3 Data and transactions

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ARC-020` | A change of state, its audit entry and its events **MUST** be written in one database transaction. | I, F | High | SPEC |
| `ARC-021` | Events **MUST** be delivered at least once and in order for each aggregate. A subscriber **MUST** record the event ID in the same transaction as its own change, so that a repeated event has no second effect. | I, F | High | SPEC |
| `ARC-022` | Background work **MUST** use durable jobs in PostgreSQL. A job **MUST** be safe to run twice, have a bounded number of attempts with growing delays, and move to a visible list of failed jobs after the last attempt. | I, F | Medium | SPEC |
| `ARC-023` | A transaction that locks more than one ledger account **MUST** lock them in ascending account ID order. | U, L | High | SPEC |
| `ARC-024` | No external call **MUST** happen while a database transaction is open. | U, R | High | SPEC |
| `ARC-025` | After an operation that changes state, reads by the same principal **MUST** reflect that change for at least 60 s, from the primary database or from a replica that has caught up to it. | I | Medium | SPEC |
| `ARC-026` | Schema changes **MUST** be forward migrations that keep the previous program version working (expand, migrate, contract), and **MUST** run without blocking writes for longer than 1 s. | I, F | High | SPEC |
| `ARC-027` | The cache **MUST** be expendable: with an empty or unreachable cache every operation **MUST** give the same result, only slower. | F | Medium | SPEC |

### 7.4 Interfaces

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ARC-030` | Every operation that changes state **MUST** require an idempotency key and follow [contracts/types.md](contracts/types.md) §6. | C, I | High | SPEC |
| `ARC-031` | Every failure **MUST** be returned as an error of [contracts/errors.md](contracts/errors.md) with its code, reason, retry advice and message key. Internal details **MUST NOT** reach the caller. | C, S | Medium | SPEC |
| `ARC-032` | Lists **MUST** use cursor pages with a maximum of 100 entries. An operation **MUST NOT** return an unbounded list. | C | Medium | SPEC |
| `ARC-033` | Every request **MUST** have a deadline, taken from the caller or the setting `api.defaultDeadline`, and passed to every dependency. | I, F | Medium | SPEC |
| `ARC-034` | Interfaces **MUST** change only by addition within a major version; a compatibility check **MUST** fail the build on a breaking change after the first release. | C | Medium | SPEC |
| `ARC-035` | A client of the previous minor version **MUST** keep working for at least 12 months after a new version is released. | C | Medium | SPEC |
| `ARC-036` | The request layer **MUST** check permission, right to act, feature, assurance level and approval of every operation from one declaration beside the interface definition, before the module is called. An operation without a complete declaration **MUST** fail the build. | U, S | High | SPEC |

### 7.5 Operation of the software

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ARC-040` | Every role **MUST** run in at least two replicas without a leader for request handling. Work that must run once **MUST** be protected by a database lock with a fencing number. | F | High | SPEC |
| `ARC-041` | A process that receives a stop signal **MUST** refuse new work, finish or hand back running work within `server.shutdownGrace`, and lose nothing. | F | High | SPEC |
| `ARC-042` | Configuration of the installation **MUST** be read once at start, validated completely, and refused with a clear message if any value is unknown or invalid. | U | Medium | SPEC |
| `ARC-043` | `GET /livez` **MUST** report whether the process runs and `GET /readyz` whether it can serve, per role and dependency, without personal data. | I | Low | SPEC |
| `ARC-044` | A complete local installation with simulators, both portals and seeded data **MUST** start with one command, `make wallet-dev`, on a machine with 16 GB of memory. | E | Medium | SPEC |

## 8. Technology

| Part | Choice | Reason |
|---|---|---|
| Backend | Go, at the version pinned in `backend/go.mod` | Same language, tools and standards as the platform |
| Interfaces | Protocol Buffers with ConnectRPC | Same as the platform; typed clients for Dart and TypeScript |
| Database | PostgreSQL 18 with a synchronous replica | Transactions, mature operation, known to every bank |
| Jobs | `river` on PostgreSQL | Already approved in the platform; no broker to run |
| App | Flutter host generated by the platform, service plugins, package `wallet_identity` | The platform is the application layer |
| Portals | React, Vite, Tailwind CSS, Base UI as fixed in [ui/portal-ui-standard.md](ui/portal-ui-standard.md); Bun as toolchain | The supplied portal standard; the toolchain is shared with Studio |
| Keys | PKCS#11 devices, cloud key services, Vault Transit; software keys in development only | Same back-ends as the platform |
| Telemetry | OpenTelemetry traces, Prometheus metrics, structured logs | Same as the platform |

Dependencies that may be used are listed in [ADR W-0013](adr/w-0013-dependencies.md).

## 9. Folder layout

```
wallet/
├── AGENTS.md  README.md  WORKLOG.md
├── docs/                     # this specification
├── proto/
│   ├── wallet/v1/            # interfaces for app, portals and partners
│   └── connector/v1/         # connector contracts
├── backend/
│   ├── cmd/{wallet-server,wallet-sim,walletctl,reqcheck}/
│   ├── internal/<module>/    # one package tree per module of module-map.md
│   ├── internal/platform/    # assertion, staff, approval and gateway clients
│   └── migrations/{core,vault,directory}/
├── connectors/<name>/        # connector programs
├── plugins/<plugin>/         # platform documents of the service plugins
├── app/{wallet_identity,superapp}/
├── portal/{kit,operations,business}/
├── countries/<code>/         # country packs
├── movements/<type>.json     # movement definitions with posting rules
├── deploy/{compose,helm,observability}/
└── test/{e2e,load,fault,security,conformance}/
```

## 10. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `api.defaultDeadline` | 10 s | 1–60 s | Installation | Restart |
| `server.shutdownGrace` | 30 s | 5–300 s | Installation | Restart |
| `server.roles` | all | any subset | Installation | Restart |

## 11. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `ARC-002/a` | A process with only the role `connector` | It starts | No connection to `vault` or to a ledger table exists, and a call to the signing client does not compile or returns `dependency not available` |
| `ARC-012/a` | Two institutions A and B with one customer each | A request with an assertion for A names the wallet of B | The answer is `WLT-0004` (not found), the same as for an ID that does not exist |
| `ARC-014/a` | The primary database of A is stopped | Customers of B send payments at the normal rate | The p95 latency of B stays within its target and no request of B fails |
| `ARC-020/a` | A movement is about to complete | The process is killed between the state change and the event | After restart either both exist or neither, and the ledger is unchanged in the second case |
| `ARC-027/a` | The cache is stopped during the end-to-end suite | The suite runs | Every test passes |
