# W-0013 Allowed dependencies

**Status:** Accepted on 2026-12-23, with the condition that each library proves to be safe (§7). Versions and licences were read on crates.io on 2026-12-22.

## Context

The platform allows only listed dependencies ([dependencies](../../../docs/engineering/dependencies.md)). The wallet system follows the same rule, with a list of its own because its backend is written in Rust ([W-0014](w-0014-backend-in-rust.md)). Every library runs inside a part and has its abilities. A library is therefore a supplier with access, and the shortest list is the safest.

## Decision

### 1. Backend and tools (Rust)

| Library | Version | Licence | Used for |
|---|---|---|---|
| `tokio`, `tokio-util`, `bytes` | 1.55, 0.7, 1.12 | MIT | Run time and buffers |
| `hyper`, `hyper-util`, `http-body-util`, `tower`, `tower-http` | 1.13, 0.1, 0.1, 0.5, 0.7 | MIT | HTTP |
| `connectrpc`, `buffa`, `buffa-types`; generators `connectrpc-codegen`, `protoc-gen-buffa`, `protoc-gen-buffa-packaging` | 0.10, 0.9, 0.9; 0.10, 0.9, 0.9 | Apache-2.0 | Interfaces and Protocol Buffers |
| `tonic`, `tonic-prost`, `prost` | 0.14, 0.14, 0.14 | MIT, Apache-2.0 | gRPC to the programs of banks, and in place of `connectrpc` for guard, PIN and evidence |
| `rustls`, `tokio-rustls`, `rustls-webpki`, `aws-lc-rs` | 0.23, 0.26, 0.103, 1.20 | Apache-2.0 or MIT, ISC | TLS and all cryptography |
| `x509-parser`, `ciborium` | 0.18, 0.2 | MIT or Apache-2.0 | Certificates, security keys. Sealing uses the HPKE that `rustls` contains, on top of `aws-lc-rs` |
| `cryptoki` | 0.12 | Apache-2.0 | Key devices through PKCS#11 |
| `zeroize`, `subtle` | 1.9, 2.6 | MIT or Apache-2.0, BSD-3-Clause | Handling of secrets |
| `spiffe` | 0.20 | Apache-2.0 | Identity of programs |
| `tokio-postgres`, `deadpool-postgres`; `cornucopia` (generator); `futures` and `postgres-types` for the code it writes | 0.7, 0.15, 1.1; 0.3, 0.2 | MIT or Apache-2.0; `cornucopia` Apache-2.0 WITH LLVM-exception | Database |
| `postgres-protocol` | 0.6 | MIT or Apache-2.0 | Change stream in `tap` |
| `object_store` | 0.14 | MIT or Apache-2.0 | Object storage |
| `serde`, `serde_json`, `jsonschema`, `quick-xml`, `csv` | 1.0, 1.0, 0.67, 0.43, 1.4 | MIT or Apache-2.0 | Formats |
| `uuid`, `jiff`, `icu` | 1.29, 1.1, 2.4 | MIT or Apache-2.0, MIT, Unicode-3.0 | IDs, time zones, calendars and texts of people |
| `icu_normalizer` | 2.4 | Unicode-3.0 | One stored form (NFC) of names with several marks on a letter, in `proofs` and `parties` |
| `icu_properties` | 2.4 | Unicode-3.0 | Kind of a character (letter, mark, digit) in names of every script, in `parties`. From the same source as `icu_normalizer`; new in the build. Approved by the maintainer on 2026-12-24 |
| `thiserror`, `arc-swap` | 2.0, 1.9 | MIT or Apache-2.0 | Error types; exchange of configuration while running |
| `rustix`, `landlock`, `seccompiler`, `caps` | 1.1, 0.4, 0.5, 0.5 | MIT or Apache-2.0 | Giving up abilities at start (`ARC-081`) |
| `tracing`, `tracing-opentelemetry`, `opentelemetry`, `opentelemetry-otlp`, `prometheus-client` | 0.1, 0.34, 0.33, 0.33, 0.26 | MIT, Apache-2.0 | Diagnosis |
| `clap` | 4.6 | MIT or Apache-2.0 | Command-line tools only |

### 2. Only inside `worker` and named connectors

| Library | Version | Licence | Used for |
|---|---|---|---|
| `image`, `zune-jpeg` | 0.25, 0.5 | MIT or Apache-2.0 | Reading and re-drawing pictures |
| `hayro` | 0.10 | MIT or Apache-2.0 | Drawing uploaded PDF pages as pictures |
| `calamine` | 0.40 | MIT | Reading spreadsheets of companies |
| `krilla`, `parley` | 0.8, 0.14 | MIT or Apache-2.0 | Receipts, statements and letters with right-to-left text and accessible structure |
| `qrcode` | 0.15 | MIT or Apache-2.0 | QR codes on printed material |
| The program `sftp` of OpenSSH, no library | Of the base image | BSD | Connector `iso20022-file`. A process of its own beside the connector, with a fixed list of host keys and arguments, never through a shell |

### 3. Tests and supply chain, never in a program

`proptest`, `turmoil`, `shuttle`, `loom`, `kani-verifier`, `cargo-fuzz`, `insta`, `criterion`, `testcontainers`, `cargo-nextest`, `cargo-mutants`, `cargo-llvm-cov`, `cargo-deny`, `cargo-vet`, `cargo-auditable`, `rcgen`, `ml-dsa`; TLA+ with its checker TLC (MIT) for the models; k6 for load, as in the platform.

### 4. Services and portals

| Item | Licence | Used for |
|---|---|---|
| PostgreSQL 18 | PostgreSQL | Databases |
| SPIRE | Apache-2.0 | Issues the identities of programs and checks machines |
| An S3-compatible object store of the operator | — | Files, archive |
| React, React Router, Tailwind CSS, Base UI, TanStack Query, Zustand, Framer Motion, Lucide, IBM Plex fonts | MIT, ISC, OFL-1.1 | Fixed by the supplied portal standard |
| Bun, Vite with its React plugin, TypeScript, Biome; for tests Playwright and `axe-core` | MIT, Apache-2.0, MPL-2.0 (`axe-core`) | Build and tests of the portals, as in the platform's Studio. Never part of a delivered file |

The app adds no package at all: storage, keys and sealing are functions of the platform's runtime ([W-0019](w-0019-functions-of-the-platform.md)).

### 5. Shorter lists

| Program | May use |
|---|---|
| `proofs` | `aws-lc-rs`, `ciborium`, `zeroize`, `subtle`, `icu_normalizer` |
| `wallet-guard`, `wallet-pin`, `wallet-tap` | `proofs`; from §1 the rows for run time, HTTP, interfaces, TLS, key devices, secrets, identity, database, giving up abilities; no other library |
| `wallet-watch` | As the guard, and `object_store`, `serde_json`, `quick-xml` |

### 6. What is written here instead of taken from outside

| Subject | Reason |
|---|---|
| Money, percentages, rates | Small; must be understood completely |
| Durable jobs, outbox, idempotency | Part of the same transactions as the data |
| Statements of [proofs](../contracts/proofs.md) and the check of security keys | One fixed form is about 300 lines; general libraries accept more forms than allowed, and the usual one is under MPL-2.0 and needs OpenSSL |
| Reading the change stream of PostgreSQL | Small, and part of the evidence |
| Rate counters, breakers, slots | Small |

### 7. Rules

- **Safety check before the first use.** The approval of a row counts only together with a passed check, recorded in `wallet/supply-chain/`: official source and publisher (`SCR-113`); no open published weakness; how past weaknesses were handled and how fast; who maintains it and when it was last released; amount and reason of `unsafe` code; what it brings along, with all optional functions switched off that are not needed; whether it was audited, fuzzed or proven. A library that fails is replaced or written here, and the maintainer is told.
- The parts that hold money, keys or PINs use the shorter lists of §5, never more.
- A new library needs a row here with licence, state of maintenance, unsafe code, and the reason why own code does not suffice.
- Versions and hashes are pinned. All libraries are kept in the repository's own mirror; a build never fetches from the Internet.
- A new version is used 14 days after its release at the earliest, except for a security correction, and only after its difference was read and recorded (`cargo vet`).
- Allowed licences: MIT, MIT-0, Apache-2.0 (also with the LLVM exception), BSD, ISC, Zlib, Unicode-3.0, OFL-1.1, PostgreSQL. No AGPL, GPL, LGPL or source-available licence. MPL-2.0 only by a new record.

## Consequences

The first package of the [build plan](../build-plan.md) builds the mirror and the checks.

## Alternatives considered

| Alternative | Reason against |
|---|---|
| `sqlx` | Larger; needs a running database while building, or stored answers |
| `tonic` for interfaces | Mature, but no plain HTTP with JSON for app, portals and partners; it is the replacement for `connectrpc` |
| `hpke` | Takes no private reports of weaknesses, had no paid audit, and would be a second set of ciphers beside `aws-lc-rs` |
| `typst`, `typst-pdf` | Bring two open weaknesses, six unmaintained libraries and 276 crates |
| `russh`, `russh-sftp` | 24 notices of weaknesses in 2026 |
| Libraries for money, rules, workflows and jobs | The needed parts are small and decide about money |
