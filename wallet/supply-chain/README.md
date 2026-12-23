# Safety check of the libraries

The record that [ADR W-0013](../docs/adr/w-0013-dependencies.md) §7 asks for. A row of the ADR counts only together with its row here. Everything was read on 2026-12-23. "Not found" means that the source was read and says nothing.

## 1. How it was checked

| Question | Source |
|---|---|
| Version, date, publisher, licence, owners | crates.io, interface and index |
| Is the published file the public source? | Every file of the package was compared by hash with the commit that the package names, in its repository |
| Published weaknesses | RustSec advisory database (commit `7024d8e1`) and the reviewed part of GitHub's advisory database. **Both are needed: 26 notices for libraries of the list stand only in the second one**: 21 for `russh`, 2 each for `buffa` and `ml-dsa`, 1 for `rustix` |
| Time to correct | Date of the notice against the date of the first corrected release |
| `unsafe` | The word counted in the code of the package itself, without its folders for tests, benchmarks and examples; tests inside `src` are counted. Reasons were read in the code |
| Crates | Everything that is built for Linux on x86-64, the library itself included, with `default-features = false` and only the functions needed here. Each tree was run through `cargo-deny` for weaknesses, unmaintained crates and licences |
| Audits, attack inputs, proofs | The nine public lists registered with `cargo-vet`, the repository (README, `fuzz/`), and the projects of OSS-Fuzz |

**Not checked:** `api.osv.dev`, github.com as a website (issues, unpublished discussions) and private notices were not reachable from here. No code was read line by line; an entry in an audit list means that its owner read that version, not the newest one. The word "audit" is used only for a paid or named outside review.

**Verdicts.** `use`: no reservation. `use with limits`: only as §3 says. `replace`: must not be added; §3 names what takes its place. [approved.toml](approved.toml) carries the verdicts for the machine.

**Reader.** `connectrpc` and `buffa` are maintained by the company whose model made this record. A second reader without that tie should confirm these two rows.

**From.** SCR-105 lets a version in 14 days after its publication. Where the newest version is younger, the first day is given; until then the older version named beside it can be used if the ADR allows its number.

## 2. Verdicts

### 2.1 Needed first

| Library, version | Published by, last release | Weaknesses, time to correct | `unsafe` | Crates | Audits, attack inputs, proofs | Verdict and reason |
|---|---|---|---|---|---|---|
| `serde` 1.0.230 | dtolnay, 2026-12-08 | None | 2: text already checked | 7 | Lists of Google, ISRG, Mozilla, Zcash up to 1.0.228 | `use` |
| `serde_json` 1.0.157 | dtolnay, 2026-12-07 | 3, all 2026-12-06; 0 to 1 day | 13: text already checked, raw values | 5 | Mozilla has read 1.0.157; OSS-Fuzz | `use`. Never below 1.0.157: nested input could exhaust the stack |
| `uuid` 1.29.3 | KodrAus, 2026-11-17 | None | 25: values known not to be zero, output buffers | 4 | Mozilla up to 1.4.1; `fuzz/` | `use` |
| `jiff` 1.1.1 | Release job of its repository, 2026-12-09 | None | 79: one packed pointer for time zones, text buffers | 3 | Google up to 0.1.24; `fuzz/` | `use`. One maintainer, well known |
| `proptest` 1.12.0 | rexmas, 2026-10-10 | None | 5 | 17 | Bytecode Alliance has read 1.12.0 | `use`, tests only |
| `tokio` 1.55.0 | Darksonn, 2026-12-20; from 2027-01-03, before that 1.54.2 from 2026-12-25 | 7 since 2021; 0 to 6 days, the last two on the same day | 1101: tasks, queues and system calls are built by hand | 13 | Zcash up to 1.42.1; model tests with `loom`; OSS-Fuzz | `use`. Older lines get corrections as well, three on 2026-12-11 |
| `bytes` 1.12.2 | Darksonn, 2026-11-17 | 1; same day | 141: shared buffers | 1 | Zcash up to 1.11.1 | `use` |
| `hyper` 1.13.1 | seanmonstar, 2026-12-07 | 7, the last in 2022; same day, an older line once 13 days, twice the correction came first | 61: buffers that are not yet filled | 26 | Bytecode Alliance 1.0.1; its parser `httparse` in OSS-Fuzz | `use`. `h2` below it: at least 0.4.16 |
| `tokio-postgres` 0.7.19 | paolobarbolini, 2026-12-03 | 1; same day | 0 | 64 | Not found | `use`. Never below 0.7.18 |
| `postgres-protocol` 0.6.13 | paolobarbolini, 2026-12-03 | 2; same day | 0 | 29 | Not found | `use`. Never below 0.6.12 |
| `deadpool-postgres` 0.15.0 | bikeshedder, 2026-12-02 | None | 0, forbidden | 63 | Not found | `use`. 1,793 lines; the run time's team co-owns it |
| `thiserror` 2.0.23 | dtolnay, 2026-12-23; from 2027-01-06, before that 2.0.21 | None | 0 | 6 | ISRG up to 2.0.18, Mozilla and Zcash up to 1.0 | `use` |
| `aws-lc-rs` 1.20.0 | justsmth (AWS), 2026-12-12; from 2026-12-26 | None; the C library below it 5 in March 2026, same day | 395: calls into the C library | 11 | Parts of AWS-LC are formally proven; attack inputs and memory checkers in its tests; a FIPS build exists | `use`. C code, but the best examined of all candidates |
| `rustls` 0.23.49 | ctz, 2026-12-11; from 2026-12-25, before that 0.23.48 | 7 since 2024; all same day | 0, forbidden | 17 | Bytecode Alliance up to 0.23.46; OSS-Fuzz | `use`. Never below 0.23.46 |
| `ciborium` 0.2.2 | rjzak, 2024-01-24 | None | 0 | 15 | Bytecode Alliance 0.2.0; Google, Zcash 0.2.2 (for test use) | `use with limits`: accepts more than one form of a value |
| `zeroize` 1.9.2 | Release job of its repository, 2026-11-17 | None | 18: writes that the compiler may not drop | 6 | Mozilla up to 1.9.1, Zcash and Bytecode Alliance 1.8.2 | `use` |
| `subtle` 2.6.1 | isislovecruft, 2024-06-24 | None | 2: one read that the compiler may not foresee | 1 | ISRG has read 2.6.1; `fuzz/` | `use`. Finished rather than abandoned; its README promises best effort, not proof |
| `testcontainers` 0.29.2 | DDtKey, 2026-12-12; from 2026-12-26, before that 0.28.0 | None | 0, forbidden | 201 | Not found | `use with limits`: tests only; the largest tree of all |
| `connectrpc` 0.10.0 | Release job of its repository, 2026-12-10; from 2026-12-24 | 1 of 2026-09-21; same day | 0, forbidden | 69 | Not found; its README reports the full conformance suite of the protocol as passed | `use with limits`: nine months of releases, not for guard, PIN or evidence |
| `connectrpc-codegen` 0.10.0 | As above | None | 0 | 29 | Not found | `use with limits`: generator only |
| `buffa` 0.9.2 | Release job of its repository, 2026-09-03; one owner | 2, only in GitHub's database: use after free, unlimited memory. Corrected 92 and 64 days **before** users were told | 26: views into received bytes | 20 | `fuzz/`; its README reports the conformance suite as passed; no outside audit found | `use with limits`: as `connectrpc` |
| `cornucopia` 1.1.0 | Release job of its repository, 2026-12-17; from 2026-12-31, before that 1.0.1 | None | 0 | 155 | Not found | `use with limits`: generator only |

## 3. Limits and replacements

### 3.1 `connectrpc`, `connectrpc-codegen`, `buffa`: use with limits

What speaks against them, in the order of weight:

- **The generated services read every request through `OwnedView` of `buffa`**, the type whose earlier form let safe code read freed memory (GHSA-9pwq-gcrx-wghh, corrected in 0.7.0). Requests as owned values exist only for handlers that are registered by hand.
- **Values read from JSON have no memory limit.** The documentation of `DecodeOptions` in `buffa` 0.9.2 says so itself: the limit of 32 MiB covers only the binary form, and `{}` costs three bytes for a whole empty message. App, portals and partners send JSON.
- They are young: first release in March 2026, eight changes that break callers in `connectrpc` since then, corrections only for the newest line and the one before. `connectrpc` also switches on `smoothutf8`, a crate of June 2026 by one person with 50 `unsafe`.

For them: the published files equal the repository, both have several maintainers from two companies (`buffa` has one owner at crates.io), found weaknesses were corrected at once, and 0.9.2 was made to close limits of this kind.

| Limit | Reason |
|---|---|
| Not in `wallet/proofs`, `wallet/guard`, `wallet/watch` | These hold money, keys, PINs and evidence and never need JSON |
| At least `connectrpc` 0.10.0 and `buffa` 0.9.2; generated code made with the same version | Earlier ones lack limits, and part of the corrections lies in the generated code |
| `max_request_body_size` and `max_message_size` set for each interface to what its messages need, never the 4 MiB of the library | The only limit that also holds for JSON |
| No `axum`, `tls`, `websocket`, `gzip`, `zstd` | TLS is ended by `rustls` directly; compression multiplies input |
| Identity and rate are checked in the layer before, not in an interceptor | An interceptor runs after the body has been read and unpacked |

**Replacement:** `tonic` 0.14 with `tonic-prost` and `prost` 0.14, for the three folders above now, and everywhere after one more weakness that touches memory. Checked in the same way: first releases in 2018 and 2017, 1 notice each in all that time (2024 and 2020), 134 and 215 million downloads in 90 days, 50 crates, `prost` read by Mozilla up to 0.14.6 and in OSS-Fuzz. Against it: `prost` calls itself "passively maintained" (corrections yes, new functions no). `tonic` has no JSON; app, portals and partners would then need a small layer of our own on `hyper` and `serde_json`. Both speak gRPC, so a part with `tonic` can be called by a part with `connectrpc`. **Neither is in the ADR yet: they need a row there.**

The generated code also needs `buffa-types`, and generating needs `protoc-gen-buffa` and `protoc-gen-buffa-packaging` of the same repository. The ADR does not name them.

### 3.2 `cornucopia`: use with limits

It runs only when code is generated: with a database of its own that holds nothing, without secrets and without network. The result is committed and read like own code. It is never a dependency of a crate. It brings `ar_archive_writer` under `Apache-2.0 WITH LLVM-exception`, which the ADR does not list; for a tool that is not delivered this is noted, not refused. Its generated crate asks for `futures` and `postgres-types`; both lack a row in the ADR.

**Replacement:** statements written by hand on `tokio-postgres`, and one test per statement that prepares it against the real database. That costs little if the statements of a module lie in one file.

### 3.3 `ciborium`: use with limits

Tried here with version 0.2.2: lengths of up to 2^63 that are only claimed lead to an allocation of at most 256 bytes and an error; 100,000 nested lists or tags end in `RecursionLimitExceeded`. But it **accepts** the number 1 written in nine bytes, a map with the same key twice, a list of open length, and bytes after the end of the value. For a signed statement each of these is a second form of the same content. Whoever reads a statement therefore writes the value again in the fixed form and refuses it when the bytes differ, and refuses rest bytes. The last release is of January 2024; the repository changed last in June 2026.

**Replacement:** a reader and writer of our own for the one fixed form of [proofs](../docs/contracts/proofs.md).

### 3.4 `testcontainers`: use with limits

Only under `[dev-dependencies]`. 201 crates, many with programs that run while building, only to start a container. **Replacement, and the better choice for new tests:** a helper of about 100 lines that calls `docker run` and waits for the port.
