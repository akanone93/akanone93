# Architecture (`ARC`)

How the whole system is built: the plugin platform, the wallet system, and everything around them. Where each thing runs, what each part can do, and above all what it cannot do. Reasons are recorded in [adr/](adr/README.md).

## 1. The idea

The system is built for the day on which an attacker is inside. Attackers use artificial intelligence: they find unknown faults within hours, try thousands of ways at once, work at the speed of machines, and imitate the voice and writing of any person. A wall around the system is therefore not enough. **The system is cut into parts so small and so poor that owning one of them is worth nothing.**

| Rule | What it means here |
|---|---|
| No part moves money on its own word, and no part checks itself | Money leaves only when the person's own signature, the engine and the guard agree; the watch computes everything again from outside |
| What is exposed owns nothing; what owns something is not exposed | The programs that the Internet can reach have no database, no key of value and no data at rest |
| Ability is missing, not forbidden | A part has no credential, no route and no function for what is not its job. There is nothing to unlock |
| Every serious harm needs two parts at once | The two differ in zone, key, administrator and code ([breach analysis](breach-analysis.md) §2) |
| Nothing lives long | Programs, machines, identities and keys are replaced all the time. A foothold ends without being found |
| Every change has a cause, and its trace is gone before the attacker is back | Causes and records leave the part within a second to a place that can only add |
| Stopping is easy, opening is hard | Any alarm may take power away within 5 s. Giving it back needs two people and time |
| Recovery is routine | A clean cell is built from sealed sources, and the genuine movements are played again from their proofs ([recovery](recovery.md)) |

## 2. The whole system

```mermaid
flowchart TB
  subgraph Phone
    PL[Plugins of the bank and mini apps] --- RT[Platform runtime: device trust, keys, sealed calls, session, PIN input, confirmation, WebAssembly]
  end
  subgraph Platform["Plugin platform (neutral)"]
    ST[Studio] --> PS[Build, sign, roll out, compare plugins]
    GW[Gateway: routes sealed calls]
    UM[USSD menus and sessions]
  end
  subgraph Cell["Wallet cell: one institution, one environment"]
    subgraph Edge
      API[api] ~~~ USSD[ussd] ~~~ BUS[business] ~~~ POR[portal] ~~~ CB[callback]
    end
    subgraph Work
      SVC[service: one process per module] ~~~ RSK[risk] ~~~ STF[staff] ~~~ WRK[worker]
    end
    subgraph Persons
      PPL[people] ~~~ IDN[identity] ~~~ PIN[PIN service]
    end
    subgraph Money
      ENG[engine: ledger, movement]
    end
    subgraph Exit
      GRD[guard] ~~~ CON[connector] ~~~ CP[connector programs] ~~~ GAT[gates: hold the credentials]
    end
    TAP[tap]
  end
  subgraph Safety["Safety zone, own administration"]
    WAT[watch] --> ARV[(archive, write once)]
  end
  REL[Release line: two builders, signatures]
  OUT[Bank core, networks, card processor, billers]
  PS -. signed plugins .-> RT
  RT == sealed ==> GW ==> API
  USSD <-- pages, sealed PIN --> UM
  UM --> API
  API --> SVC --> ENG --> GRD
  API --> IDN --> PIN
  SVC --> PPL
  ENG --> CON --> CP --> GAT --> OUT
  TAP --> WAT
  WAT -. stop, cover .-> Cell
  REL -. approved builds .-> Cell
  OUT -. statements .-> WAT
```

## 3. The plugin platform

The platform is a tool for any application: banking, shopping or taking notes. It gives every app a fast and safe mobile experience and does not know what the app is for ([ADR W-0017](adr/w-0017-neutral-platform.md)). It has four jobs:

1. **Build and deliver.** Compile, sign and release plugins, with approvals of releases, gradual rollout, comparison of variants (A/B) and an immediate stop.
2. **Run.** Render plugins as native screens, run their logic as sandboxed WebAssembly written in Rust, show the same plugins on USSD, and host mini apps.
3. **Protect what it touches**, as strongly as the security level of the app asks: signed bundles, hardware keys with DPoP, attestation of the device, signed confirmation, sealed calls, session of the application, secret input.
4. **Route.** Carry the calls of an app to the system they are meant for.

The wallet system uses this tool at its highest security level and plugs into it in layers:

| Layer of the platform | What the wallet system plugs in |
|---|---|
| Runtime in the app | Only settings: way `sealed`, request key, session of the application, secret input, permitted releases, second address ([ADR W-0019](adr/w-0019-functions-of-the-platform.md)) |
| Plugins | The service plugins of the bank, among them `access` for sign-in and recovery |
| WebAssembly functions | Rust code shared with the backend: formats, checks of input, QR codes, previews. The same source checks a form on the phone and on the server; only the server decides |
| Confirmation | The content that the person confirms, in codes and values |
| Translations | Every word that a customer reads, in the app and, as a text pack, in messages, documents and on USSD |
| Gateway | One address: the cell of the institution |
| Releases | Approval, rollout, comparison and stop of the service plugins |
| USSD | Sign-in, and the place in which the USSD gateway of the platform runs |
| Mini apps | Partners, consents, the payment sheet |
| Look | Brand of the institution |

The platform stays in Go, in its own installation, and is developed by its own sessions. For the wallet system it is necessary for the service, but never a witness for money: whatever arrives through it is checked again. If it is taken over, it can refuse to carry and it can deny the service; it cannot read a sealed call, see a PIN, confirm for a customer, start a payment or switch a protection off. The contract is [platform integration](platform-integration.md).

Everything else is part of the wallet system, is new, and is written in Rust ([ADR W-0014](adr/w-0014-backend-in-rust.md)). An endpoint that is needed only so that both can work together is built on the side of the wallet system, in Rust; the platform is changed only where a general function is missing there.

## 4. Parts of a wallet cell

A **part** is a program with one identity, one set of rights and one set of secrets. It is what an attacker owns after a break-in, and therefore the unit in which damage is counted.

| Zone | Part | Modules | Owns | Reached by |
|---|---|---|---|---|
| Edge | `api` | — | Key for sealed calls, new every day | Gateway and USSD server of the platform; phones through the second address |
| Edge | `ussd` | — | Key that signs starts and sealed PINs. The USSD gateway: a program of the platform that the institution runs. Stands on the operator's line, writes and checks each page that asks for a PIN, seals the PIN, and passes all other pages and inputs between operator and platform | Mobile operators, USSD server of the platform |
| Edge | `business` | — | Key for browser sessions of companies | Internet: companies, merchants, partners |
| Edge | `portal` | — | Key for browser sessions of staff | Staff network |
| Edge | `callback` | — | Nothing | External systems |
| Work | `service`, one process per module | accounts, transfers, payments, cards, lending, savings, agents, merchants, business, marketplace, onboarding, insights, support, trust, messages, reach | The tables of its own module | `api`, `business`, `staff` (operations), and modules named in the module map |
| Work | `risk` | risk | Its tables | `engine`, `identity`, services |
| Work | `staff`, one process per module | staff, operations, configuration, reporting, migration | The tables of its own module; the module `staff` also the signed lists of staff keys and rights | `portal` |
| Work | `worker` | — | Nothing: no network, no database. Reads and writes files of foreign origin | The part that hands it one file |
| Persons | `people` | parties, consent | Personal data | Parts with a stated purpose |
| Persons | `identity` | identity | Sessions; token key | `api`, `business`; `engine` (check of confirmations); services named in the module map |
| Persons | `pin` | PIN service of [identity](modules/identity.md) | PIN verifiers; PIN keys | `identity` |
| Money | `engine` | ledger, wallets, movement, pricing-limits, settlement | The ledger; instruction key, chain key | Services, `risk` (kept amounts), `staff`, `connector` |
| Exit | `guard` | [guard](modules/guard.md) | Register of approval keys, used approvals, counters; permit key | `engine`; for its registers `identity`, `pin`, `business`, `staff` (`GRD-042`) |
| Exit | `connector` | connectors | Call log | `engine`, services, `callback` |
| Exit | connector programs, one per external system | — | Nothing. They translate and read foreign data | `connector` |
| Exit | `gate`, one per external system | — | The credential of this system, its address, an own count. Lets a request with money out only with a permit that fits the final message | Its connector program |
| — | `tap` | Eye of the [watch](modules/watch.md) in the cell | A reading right on the change stream | Nobody |

Outside every cell:

| Part | Job | Own administration |
|---|---|---|
| `watch` | Computes money and rights again, gives cover, orders stops, keeps roots, writes the damage report | Yes |
| Archive | Keeps proofs, records, roots and backups; can only add | Yes |
| Release line | Builds twice, compares, signs, delivers; no part can be started that it has not approved | Yes |
| Plugin platform | §3 | Yes |

Four groups of administrators exist: of the cells, of guard, PIN service and gates, of the safety zone, of the release line. Nobody belongs to two of them (`ARC-086`).

**Module and part.** Modules are units of knowledge, parts are units of trust. The modules in `engine` share one program because a movement, its journal and its limits are one database transaction. Every other module runs alone. Modules call each other through interfaces that behave the same inside a program and between programs.

## 5. Cells

A **cell** serves one institution in one environment. It has its own programs, databases, keys, administrators and network, and shares nothing with another cell at run time. The number of customers of one break-in is the number of customers of one cell.

| Level | Programs | Databases | Keys | Machines | Use |
|---|---|---|---|---|---|
| `shared` | Own | Own databases on a shared server | Own keys in a shared key service | Shared | Institutions up to 100,000 customers, where the law allows it |
| `own` (default) | Own | Own servers: `core`, `vault`, `guard` | Own partition | Shared machines; guard and PIN service on separate ones | Banks in a shared installation |
| `dedicated` | Own | Own servers | Own device | Own account, network and machines | Large banks, and banks on their own servers |

Because programs are small (about 20 MB of memory each at rest), a cell needs little: a cell of the level `own` for 100,000 customers runs on three machines with 4 processor cores and 16 GB each, and two small ones for guard, PIN service and gates (`QLT-019`). A shared installation is many cells beside each other, not one system with many customers inside.

A cell lies in one country, that of the licence, and may serve customers in further places: regions with rules of their own, and other countries under the same licence ([W-0020](adr/w-0020-every-country.md)). An institution with licences in several countries runs one cell for each. Where data may be stored, processed and copied is decided by the residency table of [security](security.md) §6.4, which is signed configuration; a program refuses to write a class of data at a place that the table does not allow.

## 6. Life of a payment

```mermaid
sequenceDiagram
  autonumber
  participant P as Phone
  participant G as Gateway (platform)
  participant A as api
  participant T as service: transfers
  participant I as identity
  participant E as engine
  participant U as guard
  participant X as connector program
  participant K as gate
  participant W as watch
  P->>G: sealed call: prepare transfer
  G->>A: carries it, cannot read it
  A->>T: request with the customer's pass
  T->>E: Quote for this customer
  E-->>P: quote and confirmation content (sealed)
  P->>P: runtime shows every row; finger or PIN; signature over exactly these bytes
  P->>A: submit with evidence (sealed)
  A->>I: check evidence: key of this customer, content, used once
  I-->>E: approval
  E->>E: limits, risk, funds; hold; cause and proof stored
  E->>U: instruction and evidence
  U->>U: checks the signature itself, writes the content again, cover, caps, used once
  U-->>E: permit
  E->>X: instruction and permit
  X->>K: message for the network, with instruction and permit
  K->>K: both signatures; amount, destination and reference read in the message itself; not used
  K->>K: adds the credential and sends
  X-->>E: signed result
  E->>E: journal, state, events in one transaction
  Note over W: within 2 s computed again from proofs, statements and the change stream
```

A movement inside the cell takes the same way without guard and connector: evidence, journal and state are one transaction, and the watch checks the evidence within the same 2 s. Money that was booked without a proof has no cover, so it cannot leave ([watch](modules/watch.md) §4.2).

| Other path | Steps |
|---|---|
| Reading | Phone → `api` → module with the pass of the request → data of this person only |
| Live update | The app keeps one sealed stream; when it is closed, a push message without content tells that there is news |
| Change by staff | `portal` → module → content with digest → signatures of two people with security keys → the acting part checks both signatures itself |
| Callback | `callback` → `connector` → connector program checks the sender → signed inbound statement → `engine`, which accepts it only if the state of the movement allows it |
| Event | Written in the transaction of the change, delivered at least once, handled once |
| Background job | Runs in the part of its module with a purpose of its own; personal data only for this purpose and at a limited rate |

## 7. Safety in the substance

These properties are not controls added to the system. They are how it is made, and each is tested by an attack.

| Layer | Property |
|---|---|
| Language | Rust without unsafe code outside named libraries. A money value, a personal value, a secret and a proven approval are types; code that logs a name or pays without a proof does not compile |
| Program | Contains only the code of its part. At start it gives up everything it does not need: it cannot start another program, load code, open a foreign file or reach an address outside its list. An attempt ends the program and raises an alarm |
| Machine | Fixed image without shell, remote sign-in or package manager. It must prove its start before it receives an identity. It is replaced, never repaired |
| Identity | Each program instance has a certificate that is valid for 1 h, bound to the digest of an approved build. There is no password, key or token in a file, a variable or an image |
| Network | Every connection that is not in the call table is impossible. The table is generated from the module map |
| Database | History can only be added to. A balance changes only through the posting function. A change without a cause is refused. No part can read the tables of another |
| Data | Every person has an own key. Stolen files, copies and backups are noise. The key service limits how many persons can be opened per minute |
| Time | Programs live at most 24 h, machines 7 days, sessions of staff one shift. New programs come from the release line, not from the running system |
| Evidence | Each part tells what it does while it does it, in a chain that somebody else keeps |

## 8. Data stores

| Store | Holds | Notes |
|---|---|---|
| Database `core` | Ledger, movements, wallets, products, agents, merchants, cases, configuration | One schema and one database role per module. No names, phone numbers, identity numbers or images |
| Database `vault` | Persons and organisations, contact data, credentials, devices, consents, applications, document index | Two keys per person, one for name and phone number, one for the rest, wrapped in the key service; look-ups through keyed hashes. PIN verifiers in a schema that only `pin` can reach |
| Database `guard` | Register of keys, used approvals, counters, permits | Own server and own administrators |
| Object storage | Identity documents, statements, letters, files | Encrypted per object |
| Key service (HSM) | All keys of value | One partition per zone; keys never leave it; every use is recorded there |
| Database and store of the watch | Own computation, records, roots, proofs | In the safety zone; no names or numbers of persons |
| Archive | Backups, proofs, roots, approved builds | Can only add; under another administration and at another place |

There is no message broker, no cache server and no workflow server. Each of them would be one more thing to take over.

Other modules refer to a person only by the party ID. Destroying the key of a person therefore erases the person everywhere, also in backups, and leaves the ledger complete ([ADR W-0003](adr/w-0003-database-pair-per-institution.md)).

## 9. Module layers

```mermaid
flowchart TB
  subgraph Services
    ONB[onboarding] ~~~ ACC[accounts] ~~~ TRF[transfers] ~~~ PMT[payments] ~~~ CRD[cards] ~~~ LND[lending] ~~~ SAV[savings]
    AGT[agents] ~~~ MER[merchants] ~~~ BUS[business] ~~~ MKT[marketplace]
    INS[insights] ~~~ SUP[support] ~~~ TRS[trust] ~~~ RCH[reach] ~~~ OPS[operations] ~~~ RPT[reporting] ~~~ MIG[migration]
  end
  subgraph Foundations
    MOV[movement] ~~~ PRL[pricing-limits] ~~~ STL[settlement] ~~~ RSK[risk] ~~~ MSG[messages]
    PTY[parties] ~~~ IDN[identity] ~~~ CNS[consent] ~~~ STF[staff]
  end
  subgraph Base
    WAL[wallets] --> LED[ledger]
    CFG[configuration] ~~~ CNX[connectors]
  end
  Services --> Foundations --> Base
  GRD[guard] -.-> Foundations
  WCH[watch] -.-> Base
```

A module may call modules in its own layer or below, as the [module map](module-map.md) says. Upward communication happens only through events. Guard and watch stand outside the layers: `movement` asks the guard for every payment that leaves; no payment waits for the watch.

## 10. Consistency

- All money state of one institution lives in one primary database. A movement inside the cell is one database transaction.
- Work that crosses a network is a sequence of recorded steps. Each step can be repeated without a second effect, and the engine continues from the last recorded step after a crash.
- The engine is deterministic: the same recorded inputs give the same journals. Time, IDs and random values are inputs that are recorded, so that movements can be played again during a recovery.
- Reports and history may be up to 5 s behind. A customer always sees the effect of their own last action.

### 10.1 Work that needs several parts

Inside the engine nothing can be half done: reservation, journal, limits, state and events of a movement are one transaction. A gap can open only between the engine and a part that keeps a record of its own or gives a service of its own, such as a card, a loan, a deposit or an insurance policy. Six rules close it (`ARC-097` to `ARC-103`):

1. **One act, one movement.** What a person confirms once is one movement, or one container whose items stand on their own.
2. **Write down, then ask.** A step is stored with its key before the other part is asked. A repeat has the same key and therefore no second effect.
3. **Ask until there is an answer.** An event is only the fast way. Without it, the module asks for the result itself. Silence is never a failure.
4. **Reserve, give, book.** Money for a service is reserved first, then the service is given, then the money is booked. If the service cannot be given, the reservation ends and nothing has to be paid back.
5. **After the booking only forward.** The record of the module follows the ledger, never the reverse.
6. **Compare every day.** Each module compares its records with the movements, in both directions.

A card with a fee as an example:

| The process stops | What stands | What happens next |
|---|---|---|
| Before the movement is stored | Nothing | The app repeats with the same key |
| After the reservation, before the processor is asked | Fee reserved, card `requested` | `cards` goes on from its stored step |
| After the processor was asked, without an answer | Fee reserved, "in progress" | `cards` enquires until the answer is clear |
| After the processor has accepted, before the booking | Fee reserved, card accepted | `cards` reports again with the same key, and the engine books once |
| After the booking, before `cards` has noted it | Fee booked | `cards` asks the engine and completes its record |

## 11. Requirements

### 11.1 Structure

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ARC-001` | The backend **MUST** be written in Rust and build one program for each part of §4. A program **MUST** contain only the crates that its part needs; a test **MUST** compare the dependency graph of each program with a list. | U, S | High | WIP |
| `ARC-002` | A part **MUST** receive only the credentials, keys and routes that §4 names. A test **MUST** ask from inside each part for everything else and be refused by the other side, not by the part itself. | S | High | WIP |
| `ARC-003` | A module **MUST** read and write only its own database schema, through a database role of its own without rights on other schemas and with only the kinds of statements it needs. A test **MUST** fail the build when a crate uses the storage of another module. | I, S | High | WIP |
| `ARC-004` | The calls between modules **MUST** match [module-map.md](module-map.md). The call table, the network rules and the permitted callers in each part **MUST** be generated from it, and a test **MUST** fail on a difference or a cycle. | U, S | High | WIP |
| `ARC-005` | Transport handlers **MUST** only authenticate, authorise, translate and delegate. Business rules **MUST** live in module crates that do not depend on HTTP, RPC, a clock or a random source. | U, R | Medium | WIP |
| `ARC-006` | Code in `wallet/` **MUST** use the plugin platform only through its published network contracts, packages and documents. No file outside `wallet/` **MUST** import from `wallet/`. | U | High | WIP |
| `ARC-007` | Every interface between programs **MUST** be defined in Protocol Buffers under `wallet/proto/`. Interfaces to callers outside the cell **MUST** also answer plain HTTP with JSON. | C | Medium | WIP |
| `ARC-008` | Generated code **MUST** be committed, never edited by hand, and checked for differences in CI. | U | Low | WIP |
| `ARC-009` | An interface of a module **MUST** behave the same inside one program and between two programs: same types, errors, deadlines and repeats. One test suite **MUST** run against both forms. | C | Medium | WIP |

### 11.2 Cells and institutions

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ARC-010` | Every institution **MUST** have for each environment a cell with own programs, databases, keys, object storage and configuration. | I, S | High | SPEC |
| `ARC-011` | A program **MUST** belong to one cell for its whole life. The cell of a request **MUST** follow from the address it arrives at and **MUST** be compared with the cell named in every statement and token; a value sent by the caller **MUST NOT** select it. | S | High | WIP |
| `ARC-012` | A program of one cell **MUST NOT** be able to reach a program, database, key or file of another cell. A test **MUST** try it for every part and every store of the shared installation. | S | High | WIP |
| `ARC-013` | Creating, moving, suspending and closing a cell **MUST** be done through the release line and `walletctl`, and **MUST NOT** touch another cell. | I | Medium | SPEC |
| `ARC-014` | When a cell fails, is overloaded or is stopped, the other cells **MUST** continue within their latency targets. | F, L | High | SPEC |
| `ARC-015` | Backup, restore, schema migration, export and deletion **MUST** be possible for one cell without affecting another. | I, F | High | SPEC |
| `ARC-016` | Each institution **MUST** have the environments `test` and `live` as separate cells. Data **MUST NOT** move from `live` to `test`. | I, S | High | SPEC |
| `ARC-017` | Where a cell has the level `shared`, the portal of the institution **MUST** show the level, and the agreement of the institution **MUST** be recorded before `live`. | E, R | Medium | SPEC |

### 11.3 Data and transactions

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ARC-020` | A change of state, its cause, its audit entry and its events **MUST** be written in one database transaction. | I, F | High | WIP |
| `ARC-021` | Events **MUST** be delivered at least once and in order for each aggregate. A subscriber **MUST** record the event ID in the same transaction as its own change, so that a repeated event has no second effect. | I, F | High | WIP |
| `ARC-022` | Background work **MUST** use durable jobs in the database of the module. A job **MUST** be safe to run twice, have a bounded number of attempts with growing delays, and move to a visible list of failed jobs after the last attempt. | I, F | Medium | WIP |
| `ARC-023` | A transaction that locks more than one ledger account **MUST** lock them in ascending account ID order. | U, L | High | WIP |
| `ARC-024` | No external call and no call to another part **MUST** happen while a database transaction is open. | U, R | High | WIP |
| `ARC-025` | After an operation that changes state, reads by the same principal **MUST** reflect that change for at least 60 s, from the primary database or from a replica that has caught up to it. | I | Medium | WIP |
| `ARC-026` | Schema changes **MUST** be forward migrations that keep the previous program version working (expand, migrate, contract), and **MUST** run without blocking writes for longer than 1 s. | I, F | High | WIP |
| `ARC-027` | A copy kept in memory for speed **MUST** be expendable: with empty copies every operation **MUST** give the same result, only slower. | F | Medium | WIP |
| `ARC-028` | Tables of history (journals, lines, movements, transitions, approvals, audit entries, causes) **MUST** allow only adding, by the rights of every database role and by the database itself. | I, S | High | WIP |
| `ARC-029` | A balance **MUST** change only inside the posting function of the ledger, which refuses an unbalanced or uncaused journal. No role **MUST** have a direct right to change it. | I, S | High | WIP |

### 11.4 Interfaces

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ARC-030` | Every operation that changes state **MUST** require an idempotency key and follow [contracts/types.md](contracts/types.md) §6. | C, I | High | WIP |
| `ARC-031` | Every failure **MUST** be returned as an error of [contracts/errors.md](contracts/errors.md) with its code, reason, retry advice and message key. Internal details **MUST NOT** reach the caller. | C, S | Medium | WIP |
| `ARC-032` | Lists **MUST** use cursor pages with a maximum of 100 entries. An operation **MUST NOT** return an unbounded list. | C | Medium | WIP |
| `ARC-033` | Every request **MUST** have a deadline, taken from the caller or the setting `api.defaultDeadline`, and passed to every dependency. | I, F | Medium | WIP |
| `ARC-034` | Interfaces **MUST** change only by addition within a major version; a compatibility check **MUST** fail the build on a breaking change after the first release. | C | Medium | WIP |
| `ARC-035` | A client of the previous minor version **MUST** keep working for at least 12 months after a new version is released. | C | Medium | WIP |
| `ARC-036` | The request layer **MUST** check permission, right to act, feature, assurance level and approval of every operation from one declaration beside the interface definition, before the module is called. An operation without a complete declaration **MUST** fail the build. | U, S | High | WIP |

### 11.5 Operation of the software

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ARC-040` | Every part **MUST** run in at least two instances without a leader for request handling. Work that must run once **MUST** be protected by a database lock with a fencing number. | F | High | WIP |
| `ARC-041` | A program that receives a stop signal **MUST** refuse new work, finish or hand back running work within `server.shutdownGrace`, and lose nothing. A program that is killed at any moment **MUST** lose nothing either. | F | High | WIP |
| `ARC-042` | Configuration of the installation **MUST** be read once at start, validated completely, and refused with a clear message if any value is unknown or invalid. | U | Medium | WIP |
| `ARC-043` | `GET /livez` **MUST** report whether the program runs and `GET /readyz` whether it can serve, per dependency, without personal data, and only to the machine it runs on. | I | Low | WIP |
| `ARC-044` | A complete local installation with simulators, both portals, guard, watch and seeded data **MUST** start with one command, `make wallet-dev`, on a machine with 16 GB of memory. | E | Medium | SPEC |

### 11.6 Containment

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ARC-080` | A part of the edge **MUST NOT** hold a database connection, personal data at rest, or a key other than the one §4 names for it. | S | High | SPEC |
| `ARC-081` | Before it serves the first request, every program **MUST** give up the ability to start programs, to load code, to gain rights, to use system calls outside its list, to open files outside its folder and to connect to addresses outside its list. An attempt **MUST** end the program and raise an alarm. | S, F | High | WIP |
| `ARC-082` | An image **MUST** contain one statically linked program and its data, and no shell, interpreter, package manager or debugger. It **MUST** run without root rights on a file system that cannot be written. | S, U | High | SPEC |
| `ARC-083` | A machine **MUST** prove its start and its image to the identity service of the cell before a program on it receives an identity. A machine **MUST NOT** offer remote sign-in. | S | High | SPEC |
| `ARC-084` | A program **MUST** authenticate with a certificate of at most 1 h, given only to an approved build on a proven machine, towards other parts, databases, key service and archive. Passwords and long-lived keys between parts **MUST NOT** exist. | S, U | High | WIP |
| `ARC-085` | Every program instance **MUST** be replaced by a new one after at most `cell.programLife` and every machine after at most `cell.machineLife`, without interruption of service. | F, S | High | SPEC |
| `ARC-086` | Cells, guard with PIN service and gates, safety zone and release line **MUST** have separate administrators, accounts and sign-in. A check **MUST** refuse a person in two of these groups. | S, R | High | SPEC |
| `ARC-087` | A call on behalf of a person **MUST** carry the pass of the request ([proofs](contracts/proofs.md) §2.4): session token and the signature of the phone over operation, content and time. Every part on the way **MUST** check it itself, and that the call belongs to the operation it names. A part **MUST NOT** accept a party ID from another part as proof. | S | High | WIP |
| `ARC-088` | A call without a person (job, event) **MUST** name a purpose from the list of its module. The receiving part **MUST** return only the fields registered for this purpose, count them, and refuse above the rate of the purpose. | S, L | High | WIP |
| `ARC-089` | Files and messages of foreign origin (images, documents, ISO 20022, spreadsheets, archives) **MUST** be read only in `worker` or in a connector program, in a process that is started for one file, has no network and no database, and ends afterwards. | S, F | High | WIP |
| `ARC-090` | Unsafe code **MUST** be forbidden in every crate of the wallet system. A library that contains it **MUST** be on the list of [ADR W-0013](adr/w-0013-dependencies.md) with its reason. | U | High | WIP |
| `ARC-091` | Values of money, personal values, secrets and proven approvals **MUST** be types of their own. Writing a personal value or a secret into a log, an event, an error or a record, and calling a function that moves money without a proven approval, **MUST** fail to compile; tests **MUST** hold examples that do not compile. | U, S | High | WIP |
| `ARC-092` | The engine **MUST** give the same journals, states and events for the same recorded inputs. A test **MUST** play one day of movements twice and compare every byte. | P, M | High | SPEC |
| `ARC-093` | Guard, PIN service, gate and watch **MUST** be built from own source folders with own lists of dependencies, and **MUST** share with the backend only the library of [proofs](contracts/proofs.md) and the interface definitions in `wallet/proto/`, from which each workspace generates its own code. | U, R | High | WIP |
| `ARC-095` | A new version of an outside library or of the compiler **MUST NOT** reach the cells, the guard with PIN service and gates, and the watch within the same 30 days. A security correction may shorten this to 48 h between two of them. | U, R | High | SPEC |
| `ARC-096` | Rust code that is used on the phone as WebAssembly and in the backend **MUST** come from the same source crate and pass the same tests in both forms. A result computed on the phone **MUST NOT** be used for a decision about money. | U, C, S | Medium | SPEC |
| `ARC-094` | A stop of the platform, the watch, the release line or the key service of another zone **MUST NOT** stop the parts of a cell that do not need them at that moment. What still works in each case is written in [recovery](recovery.md) §5 and tested. | F | High | SPEC |

### 11.7 Work that needs several parts

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ARC-097` | What a person confirms once **MUST** be carried out as one movement, or as one container whose items stand on their own. The declaration of an operation (`ARC-036`) **MUST** name its steps, and the build **MUST** fail when it names two movements that only make sense together. | U, R | High | SPEC |
| `ARC-098` | Before a module asks another part for something with an effect, it **MUST** store the step in the transaction of its own change: part, operation, key, hash of the content and time of the next question. A repeat **MUST** carry the same key and the same content. | I, F | High | WIP |
| `ARC-099` | If no answer arrives, then the step **MUST** stay open. The module **MUST** ask for the result after `flow.checkAfter` and then at growing intervals up to `flow.checkMax`, whether or not an event arrives, and **MUST NOT** treat silence as a failure. | F, P | High | WIP |
| `ARC-100` | Every state that waits for another part **MUST** name what ends it, for a movement each of its five final states, and the time after which staff see it. The build **MUST** fail on a waiting state without them. | U | High | WIP |
| `ARC-101` | Where a service is given for money, the module **MUST** have the money reserved first, give or buy the service second, and have the money booked last ([movement](modules/movement.md) §3.1). If the service is refused, then the reservation **MUST** end and nothing **MUST** be booked. | I, F, E | High | WIP |
| `ARC-102` | When money has been booked, the module that owns the service **MUST** complete its record. A reason against it that appears later **MUST** lead to a case for staff or to a movement back, never to a record that contradicts the ledger. | F, P | High | SPEC |
| `ARC-103` | Each business day, every module **MUST** compare its records with the movements they name, in both directions, and report each difference. A record that is still open `flow.staffAfter` after its movement became final **MUST** stand in the list of failed jobs. | I, F | High | WIP |
| `ARC-104` | While a step is open, the app, the portals and USSD **MUST** show that it is in progress and which amount is reserved, never a success or a failure. Another tap **MUST** lead to the same step. | E, F | High | SPEC |
| `ARC-105` | Every part of §4 **MUST** be a program of the release, and **MUST NOT** hold a port that answers in the place of another part. The build **MUST** write a register of every port of every program with the part, the operation and the adapter behind it, and **MUST** fail on a port without one. | U, S | High | SPEC |
| `ARC-106` | Every part **MUST** deliver the events of its modules while it runs, and every receiver that the documents name **MUST** take them in the running cell. The build **MUST** fail on a named receiver that no program subscribes, and on an event of a delivered message rule that no program brings to `messages`. | U, E | High | SPEC |
| `ARC-107` | Every job **MUST** stand in one register with its module, program, rhythm, longest delay and what customers notice when it is missing. A program **MUST** start every job registered for it, and the build **MUST** fail on a job that no program starts. | U, E | High | SPEC |
| `ARC-108` | If a job has not succeeded within its longest delay, or not at all since its program started, then staff **MUST** be alerted with its name and effect. For day closing, cover, reconciliation and what follows a permit, the watch **MUST** get a signal. | F, E | High | SPEC |

## 12. Technology

| Part | Choice | Reason |
|---|---|---|
| Backend, guard, watch, connectors, tools | Rust, edition 2024, version pinned in `rust-toolchain.toml` | Memory safety without pauses; small programs; rules in the type system |
| Run time | `tokio`, `hyper`, `tower` | The common base of network programs in Rust |
| Interfaces | Protocol Buffers with ConnectRPC (`connectrpc`), which also serves gRPC and plain HTTP | One contract for Rust, Dart, TypeScript and connectors of banks |
| Database | PostgreSQL 18 with a synchronous replica; `tokio-postgres` with generated, checked queries | Transactions, mature operation, known to every bank |
| Encryption | `rustls` with `aws-lc-rs` | Memory-safe TLS; a validated module is available |
| Identity of programs | SPIFFE, issued by SPIRE | Open standard, short-lived certificates, proof of the machine |
| Keys | PKCS#11 devices, cloud key services | One interface |
| App | Runtime of the platform and service plugins; no package of the wallet system | The platform is the application layer |
| Portals | React, Vite, Tailwind CSS, Base UI as fixed in [ui/portal-ui-standard.md](ui/portal-ui-standard.md); Bun as toolchain | The supplied portal standard |
| Machines | Image that cannot be changed, with verified start, for Kubernetes or single servers | Replaced instead of repaired |
| Telemetry | OpenTelemetry traces, Prometheus metrics, structured logs, separate from the records of the watch | Diagnosis and evidence are two things |

Dependencies that may be used are listed in [ADR W-0013](adr/w-0013-dependencies.md).

## 13. Folder layout

```
wallet/
├── AGENTS.md  README.md  WORKLOG.md
├── docs/                     # this specification
├── notes/                    # one note for each step of build-plan.md, one for each closed wave
├── proto/
│   ├── wallet/v1/            # interfaces for app, portals, partners and between parts
│   └── connector/v1/         # connector contracts
├── proofs/                   # library of contracts/proofs.md with test vectors
├── backend/                  # Cargo workspace
│   ├── kit/<name>/           # shared crates: money, ids, errors, request, db, jobs, events, audit, record, sandbox
│   ├── modules/<module>/     # one crate per module of module-map.md
│   ├── fakes/<module>-fake/  # answers from a script for tests of other modules; never in a release
│   ├── parts/<part>/         # one program per part
│   ├── tools/{walletctl,wallet-sim,reqcheck}/
│   └── migrations/{core,vault}/
├── guard/                    # Cargo workspace: wallet-guard, wallet-pin, wallet-gate
├── watch/                    # Cargo workspace: wallet-watch, wallet-tap; console/ is the safety console with its own copy of the portal kit
├── connectors/<name>/        # connector programs
├── models/                   # formal models of movement, settlement, guard, stop orders, replay
├── plugins/<plugin>/         # platform documents of the service plugins
├── app/superapp/             # the app itself with its configuration
├── portal/{kit,operations,business}/   # parts of ui/portal-ui-extensions.md §4 and the two portals
├── countries/<code>/         # country packs
├── movements/<type>.json     # movement definitions with posting rules
├── deploy/{compose,helm,machines,observability}/
└── test/{e2e,load,fault,security,breach,conformance,reviews,results}/
```

## 14. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `api.defaultDeadline` | 10 s | 1–60 s | Installation | Restart |
| `server.shutdownGrace` | 30 s | 5–300 s | Installation | Restart |
| `flow.checkAfter` | 30 s | 5 s–5 min | Installation | Live |
| `flow.checkMax` | 15 min | 1 min–1 h | Installation | Live |
| `flow.staffAfter` | 1 h | 10 min–24 h | Installation | Live |
| `cell.level` | `own` | `shared`, `own`, `dedicated` | Installation | Four-eyes |
| `cell.programLife` | 24 h | 1–72 h | Installation | Four-eyes |
| `cell.machineLife` | 7 d | 1–30 d | Installation | Four-eyes |
| `cell.identityLife` | 1 h | 5 min–4 h | Installation | Four-eyes |

## 15. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `ARC-002/a` | A test program with the identity and rights of the part `connector` | It asks every database, key, part and address for everything it can name | It receives its own schema and its own peers. Every other request is refused by the other side, and each refusal is in the records |
| `ARC-012/a` | Two cells A and B on the same machines | Every part of A tries every part and store of B | No connection is made; the attempts raise alarms in the watch |
| `ARC-014/a` | The database of A is stopped | Customers of B send payments at the normal rate | The p95 latency of B stays within its target and no request of B fails |
| `ARC-020/a` | A movement is about to complete | The process is killed between the state change and the event | After restart either both exist or neither, and the ledger is unchanged in the second case |
| `ARC-027/a` | All copies in memory are switched off | The end-to-end suite runs | Every test passes |
| `ARC-029/a` | The database role of `engine` | It runs `UPDATE` on a balance | The database refuses, and an alarm names role, instance and statement kind |
| `ARC-099/a` | The payout of a loan is completed, and its event is lost | 30 s pass | `lending` has asked the engine with its key; the loan is `active`, and no second payout exists |
| `ARC-101/a` | A card with a fee of ETB 100.00; the processor refuses it | The answer arrives | The reservation has ended, no fee is booked, and the card is `cancelled` |
| `ARC-103/a` | A record of `savings` says `opening`, and its movement has been `completed` for 2 h | The daily comparison runs | The difference is reported with both IDs, and the record stands in the list of failed jobs |
| `ARC-105/a` | The program of `lending` is linked with a port to `risk` that always answers "down" | The release is built | The build fails and names program, port and operation |
| `ARC-108/a` | The day end of `lending` runs daily with a longest delay of 26 h; its database role was withdrawn | 26 h have passed since the last success | Staff see "interest and arrears are not worked out" with the name of the job |
| `ARC-080/a` | The program `api` with a planted fault that lets the attacker run code | The attacker reads memory, files and environment and tries all addresses | Found are the day's key for sealed calls and the calls of customers who are active at that moment. No stored data, no signing key, no way to a payment |
| `ARC-081/a` | A planted fault in `service` for `messages` | It tries to start a shell | The program ends, a clean one takes its place within 5 s, and the watch shows the attempt with part, instance and build |
| `ARC-087/a` | A taken-over `service` for `cards` | It asks `people` for the name of a customer who is not signed in | The request has no pass of this person and no registered purpose and is refused and recorded |
| `ARC-087/b` | A taken-over `api` keeps the pass of a customer who asked for the balance | It uses the pass 10 s later to ask for the list of payees | Refused: the pass names another operation |
| `ARC-089/a` | An uploaded picture that takes over the reader | It runs in `worker` | It finds one file, no network, no database, and its process ends after the time limit |
| `ARC-091/a` | A line of code that writes a phone number into a log | The code is built | The build fails with a message that names the type |
| `ARC-092/a` | The recorded inputs of one simulated day with 200,000 movements | They are played into two empty cells | Both ledgers have the same root |
