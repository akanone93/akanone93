# Safety check of the libraries

The record that [ADR W-0013](../docs/adr/w-0013-dependencies.md) §7 asks for. A row of the ADR counts only together with its row here. Everything was read on 2026-12-23. "Not found" means that the source was read and says nothing.

## 1. How it was checked

| Question | Source |
|---|---|
| Version, date, publisher, licence, owners | crates.io, interface and index |
| Is the published file the public source? | Every file of the package was compared by hash with the commit that the package names, in its repository (`object_store`: with its tag). All libraries of §2.1 to §2.3 are equal except `zune-jpeg` 0.5.17 (§3.10). The items of §2.4 and indirect crates were not compared |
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

### 2.2 The rest of ADR §1

| Library, version | Published by, last release | Weaknesses, time to correct | `unsafe` | Crates | Audits, attack inputs, proofs | Verdict and reason |
|---|---|---|---|---|---|---|
| `tokio-util` 0.7.20 | Darksonn, 2026-10-09 | None | 29 | 14 | Zcash up to 0.7.11 | `use` |
| `hyper-util` 0.1.22 | seanmonstar, 2026-12-09; before that 0.1.21 | None | 15 | 33 | Zcash up to 0.1.6 | `use`, without the functions for proxies |
| `http-body-util` 0.1.5 | seanmonstar, 2026-08-12 | None | 1 | 7 | Zcash up to 0.1.2 | `use` |
| `tower` 0.5.3 | seanmonstar, 2026-01-12 | None | 0, forbidden | 15 | Google 0.4.13 (for test use) | `use` |
| `tower-http` 0.7.1 | seanmonstar, 2026-08-31 | 1 of 2022, only on Windows; same day | 1 | 15 | Google 0.3.4 (for test use) | `use`, without serving files |
| `tokio-rustls` 0.26.6 | djc, 2026-09-28 | 1 of 2020; same day | 0 | 20 | Bytecode Alliance 0.24.0 | `use` |
| `rustls-webpki` 0.103.17 | cpu, 2026-11-12 | 6, five of them in 2026; same day | 0 | 14 | Bytecode Alliance and Zcash up to 0.103.16; `fuzz/` | `use`. Never below 0.103.16; five notices in one year show that it is being searched |
| `x509-parser` 0.18.1 | chifflier, 2026-02-05 | None | 0, forbidden | 43 | `fuzz/` | `use`, to read fields of a certificate that `rustls-webpki` has accepted |
| `hpke` 0.15.3 | rozbb, 2026-12-13 | None | 0 | 33 | Its README: no paid audit; Cloudflare looked at 0.8 | `replace`: takes no private reports, second set of ciphers; §3.5 |
| `cryptoki` 0.12.1 | ionut-arm, 2026-09-16 | 1; same day | 114: calls of the C interface of the key device | 8 | Not found | `use`. Never below 0.12.1 |
| `spiffe` 0.20.0 | Release job of its repository, 2026-12-22; from 2027-01-05, before that 0.19.0 | None | 1, in a test | 122 | Its README: no independent audit; `fuzz/` | `use with limits`: one person, 122 crates; §3.6 |
| `object_store` 0.14.3 | alamb, 2026-12-13; from 2026-12-27, before that 0.14.2 | 1 of 2024; correction 2 days earlier | 2 | 138 | Not found | `use with limits`: brings `chrono`, unmaintained since 2026-09-14; §3.8 |
| `jsonschema` 0.67.0 | Stranger6667, 2026-12-20; from 2027-01-03 | None | 0 | 60 | `fuzz/` | `use with limits`: one licence outside the ADR; §3.9 |
| `quick-xml` 0.43.0 | Mingun, 2026-12-20; from 2027-01-03 | 2 of 2026-06-29; same day | 0, forbidden | 2 | Mozilla up to 0.41.0 (for test use); OSS-Fuzz | `use with limits`: §3.9 |
| `csv` 1.4.0 | BurntSushi, 2025-10-17 | None | 4 | 6 | Not found | `use` |
| `icu` 2.4.0 | robertbastian, 2026-10-22 | None | 0; its parts were not counted | 60 | `fuzz/` | `use`. Made by the Unicode organisation |
| `arc-swap` 1.9.5 | vorner, 2026-11-09 | 1 of 2020; 1 day | 66: exchange without a lock | 2 | Not found | `use` |
| `rustix` 1.1.7 | sunfishcode, 2026-12-22; from 2027-01-05, before that 1.1.6 | 2; same day (2026) | 1606: system calls | 3 | Bytecode Alliance up to 0.38.43 | `use`. Never below 1.1.6 |
| `landlock` 0.4.8 | l0kod, 2026-11-20 | None | 46: system calls | 11 | Not found | `use`. By the author of the function in the kernel |
| `seccompiler` 0.5.0 | alindima, 2025-03-07 | None | 4: system calls | 2 | Google 0.3.0 | `use`. Old release, repository alive (2026-07) |
| `caps` 0.5.6 | lucab, 2025-10-17 | None | 10: system calls | 2 | Not found | `use` |
| `tracing` 0.1.45 | hds, 2026-12-14; from 2026-12-28, before that 0.1.44 | 1 of 2023; same day | 7 | 8 | Google, Mozilla up to 0.1.41 | `use` |
| `tracing-opentelemetry` 0.34.0 | mladedav, 2026-09-23 | None | 3 | 18 | Not found | `use` |
| `opentelemetry` 0.33.1, `opentelemetry-otlp` 0.33.1 | cijothomas, 2026-10-09 | None | 0 | 10, 72 | Not found | `use`. The sender brings `tonic` and `prost`; it speaks only to the own collector |
| `prometheus-client` 0.26.0 | krisztianfekete, 2026-11-11 | None | 0, forbidden | 15 | Not found | `use` |
| `clap` 4.6.10 | epage, 2026-11-24 | None | 0, forbidden | 10 | Google up to 4.5.32 (for test use) | `use`, command-line tools only |

### 2.3 Only inside `worker` and named connectors (ADR §2)

| Library, version | Published by, last release | Weaknesses, time to correct | `unsafe` | Crates | Audits, attack inputs, proofs | Verdict and reason |
|---|---|---|---|---|---|---|
| `image` 0.25.10 | 197g, 2026-03-10 | 2, the last in 2020; same day and 6 days | 6 | 19 | Google 0.24.6; OSS-Fuzz | `use with limits`: §3.10 |
| `zune-jpeg` 0.5.17 | etemesi254, 2026-12-16 | None | 218: vector instructions | 2 | Google 0.4.19; `fuzz/`, daily according to its README | `use with limits`: **only 0.5.15; the source of 0.5.17 is not public**; §3.10 |
| `hayro` 0.10.0 | LaurenzV, 2026-12-07 | None | 0, forbidden | 75 | `fuzz/`; 17 months old | `use with limits`: by its own README many ways to exhaust it; §3.10 |
| `calamine` 0.40.0 | jmcnamara, 2026-12-07 | 3, two of them in autumn 2026; 5 days, 28 days in 2021 | 0 | 42 | `fuzz/` | `use with limits`: never below 0.39.0; §3.10 |
| `typst`, `typst-pdf` 0.15.1 | laurmaedje, 2026-07-17 | None of its own; **two open ones and six unmaintained crates below it** | 0 | 276, 264 | OSS-Fuzz | `replace`: §3.7 |
| `qrcode` 0.15.0 | kennytm, 2026-11-19 | None | 0 | 1 | Google 0.13.0 (for test use) | `use` |
| `russh` 0.66.2 | Eugeny, 2026-12-15 | **28 notices, 24 of them in 2026**; where dates were compared, the correction was out by the day of the notice | 0 | 101 | Not found | `replace`: §3.11 |
| `russh-sftp` 4.0.0 | AspectUnk, 2026-11-21 | None | 3 | 36 | Not found | `replace`: falls with `russh` |

### 2.4 Tests and supply chain (ADR §3)

None of them is part of a program. Libraries stand only under `[dev-dependencies]`; tools are installed at the version of [approved.toml](approved.toml).

| Item, version | Published by, last release | Weaknesses | Verdict and reason |
|---|---|---|---|
| `turmoil` 0.7.2 | mcches, 2026-04-24 | None | `use` |
| `shuttle` 0.9.12 | sarsko (AWS), 2026-12-11; before that 0.9.11 | None | `use` |
| `loom` 0.7.3 | Darksonn, 2026-11-08 | None | `use` |
| `insta` 1.49.0 | mitsuhiko, 2026-10-03 | None | `use` |
| `criterion` 0.8.2 | Release job, 2026-02-04 | None | `use`; ISRG has read 0.8.2 |
| `rcgen` 0.14.12 | cpu, 2026-12-07 | None | `use`, for certificates of tests |
| `ml-dsa` 0.1.3 | Release job, 2026-12-09; before that 0.1.2 | 3 in winter 2025/26: time leak, two wrong decisions about signatures | `use with limits`: only to compare results in tests, never to sign or check |
| `cargo-deny` 0.22.3, `cargo-auditable` 0.7.8, `cargo-llvm-cov` 0.9.4, `cargo-mutants` 27.1.0, `cargo-fuzz` 0.13.2 | embark-studios, Shnatsel, release job, release job, fitzgen | None | `use` |
| `cargo-vet` 0.10.4 | afranchuk, 2026-12-08 | None | `use`; 0.10.5 from 2026-12-25 |
| `cargo-nextest` 0.9.152 | Release job, 2026-11-13 | 1 of 2026-10-26: foreign recordings run code; same day | `use`, never below 0.9.150 |
| `kani-verifier` 0.68.0 | feliperodri, 2026-09-16 | None | `use` |

### 2.5 Rows added after the first check

Checked on 2026-12-23 in the same way. GitHub's database was read at commit `c0fde03e`, RustSec at `f8cd9315`. `api.osv.dev` was refused by the network here as well.

| Library, version | Published by, last release | Weaknesses, time to correct | `unsafe` | Crates | Audits, attack inputs, proofs | Verdict and reason |
|---|---|---|---|---|---|---|
| `icu_normalizer` 2.4.0 | robertbastian, 2026-10-22; owners are the release team of the Unicode organisation and one of its members | None in either database, for it or for a crate below it | 36, and 18 in its data: characters and UTF-8 that are known to be valid, pointers inside one UTF-16 text | 26, of them 9 only while building | Google up to 2.0.0-beta2, Mozilla up to 2.1.1, neither has read 2.4.0; `fuzz/`; private reports through GitHub | `use`, only in `proofs` and `parties` |
| `futures` 0.3.34 | taiki-e, 2026-08-11; owner is the Rust organisation | 4 of 2020 in its parts; 1 to 31 days | 0; its parts 237: tasks, wakers, shared state | 10 | Google up to 0.3.31; Mozilla and Bytecode Alliance have the step to 0.3.34 for itself or `futures-util` | `use`; §2.7 |
| `postgres-types` 0.2.15 | paolobarbolini, 2026-12-03; 2 owners, `rust-postgres` | None of its own; its crate `postgres-protocol` 2 of 2026, corrected in 0.6.12 | 0 | 36 with `derive` | Embark has read 0.2.5 only | `use`; never with `postgres-protocol` below 0.6.12; §2.7 |
| `buffa-types` 0.9.2 | Release job of `anthropics/buffa`, 2026-09-03; one owner | None of its own; `buffa` 2, see §2.1 | 0 | 21 with `json` | None found; `fuzz/` | `use with limits`: as `buffa`, §3.1 |
| `protoc-gen-buffa`, `protoc-gen-buffa-packaging` 0.9.2 | As `buffa-types` | None | 0; below them `smoothutf8` 55 | 19 each | None found | `use with limits`: generator only |
| `tonic` 0.14.9; 0.14.10 from 2026-12-24, 0.14.11 from 2026-12-30 | Release job of `grpc/grpc-rust`, 2026-12-16; owners at crates.io are two persons and the `hyperium` team | 1 of 2024; correction 5 days before the notice | 15: buffers and header names seen as another type | 57 with `tonic-prost` and `prost` | Google 0.8.1, Zcash up to 0.13.1, none has read 0.14; SECURITY.md | `use with limits`: §2.7 |
| `tonic-prost` 0.14.9, as `tonic` | As `tonic` | None | 0 | Counted with `tonic` | Not found | `use`, always the version of `tonic` |
| `prost` 0.14.6 | LucioFranco, 2026-11-12; owners one person and a team of `tokio-rs` | 2 (2020, and 2021 in `prost-types`); same day | 13: numbers read without a second bounds check, text bytes | 10 | Mozilla up to 0.14.6, Zcash 0.14.1; `fuzz/`, OSS-Fuzz | `use`. "Passively maintained": corrections, no new functions |
| `krilla` 0.8.2 | LaurenzV, 2026-06-04; 2 owners, mostly one author | None | 0, forbidden | 48 | None found; no `fuzz/` seen | `use with limits`: §2.7 |
| `parley` 0.14.0 | tomcur, 2026-12-02; 7 owners (Linebender) | None | 0; below it `memmap2` 111, `fontique` 66, `harfrust` 32 | 50 | None found; no `fuzz/` seen | `use with limits`: §2.7 |

### 2.6 `icu_normalizer`: how it is used

Only the function `compiled_data`; `utf8_iter`, `utf16_iter`, `serde`, `datagen`, `icu_properties`, `harfbuzz_traits` and `write16` stay off (`utf8_iter` still arrives as a crate, because a crate below needs it). No function narrows the data to NFC: the data crate holds the tables of all forms, and the linker keeps what is used. So `proofs` calls only `ComposingNormalizerBorrowed::new_nfc`. It was built here with that call alone; the size of a program was not measured. The 48 published files of the library and its data equal the repository at the commit they name. A new Unicode version can change what is one stored form only for characters that were unassigned before, so `proofs` must go on refusing those.

`parties` uses it too, for the same stored form of names of customers.

`icu_properties` 2.4.0 (read on 2026-12-24): published on 2026-10-22 by robertbastian; owners are the release team of the Unicode organisation and two of its members. The 20 files of the library and the 146 files of its data equal the repository at the commit they name (`031d9e89`). `cargo-deny` reports no notice for the tree of `parties`. The word `unsafe` stands 0 times in the code of both crates and 234 times in the tables of the data. Verdict: `use`, only in `parties`.

### 2.7 The other rows added later

Sources as above. The published files equal the repository at the commit they name; for `futures`, `postgres-types` and `tonic` the README is the one at the root of the repository. `tonic` moved from `hyperium/tonic` to `grpc/grpc-rust`: both addresses answered with the same version tags here. No `SECURITY.md` was found for `futures`, `rust-postgres`, `prost`, `krilla` or `parley`; the settings pages of GitHub were not seen. No crate of these trees has an open notice in either database. The crates were built here with the functions named below; no program was written that calls them, apart from `icu_normalizer`.

| Library | Limits |
|---|---|
| `futures` | Only `std`, `async-await`. No `executor` or `thread-pool`: the only run time is `tokio` |
| `postgres-types` | Only `derive` (the generated code of `cornucopia` uses it), `with-uuid-1`, `with-serde_json-1`, `with-jiff-1` |
| `tonic` | Only `codegen`, `server`, `channel`. No `router` (it brings `axum`), no compression, no `tls-*`: TLS is ended by `rustls`. The size of a message is set for each interface |
| `prost` | Never `no-recursion-limit` |
| `krilla` | Only in `worker`. No `raster-images` (it would bring picture readers, among them `zune-jpeg`), no `simple-text` (it brings crates marked unmaintained), no `pdf`. So no bitmap logo; drawings are vectors |
| `parley` | Only in `worker`. No `system`: fonts are files of the program, never those of the machine. `complex-scripts` (line breaks in Thai, Lao, Khmer, Burmese) adds no crate |

Generating code for `tonic` needs `tonic-prost-build` or `prost-build`. The ADR names neither, so neither was checked: that is needed before the first use of `tonic`.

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

**Replacement:** `tonic` 0.14 with `tonic-prost` and `prost` 0.14, for the three folders above now, and everywhere after one more weakness that touches memory. Checked in the same way: first releases in 2018 and 2017, 1 notice each in all that time (2024 and 2020), 134 and 215 million downloads in 90 days, 50 crates, `prost` read by Mozilla up to 0.14.6 and in OSS-Fuzz. Against it: `prost` calls itself "passively maintained" (corrections yes, new functions no). `tonic` has no JSON; app, portals and partners would then need a small layer of our own on `hyper` and `serde_json`. Both speak gRPC, so a part with `tonic` can be called by a part with `connectrpc`. Both have their row in the ADR and their check in §2.5.

The generated code also needs `buffa-types`, and generating needs `protoc-gen-buffa` and `protoc-gen-buffa-packaging` of the same repository (§2.5).

### 3.2 `cornucopia`: use with limits

It runs only when code is generated: with a database of its own that holds nothing, without secrets and without network. The result is committed and read like own code. It is never a dependency of a crate. It brings `ar_archive_writer` under `Apache-2.0 WITH LLVM-exception`, which the ADR does not list; for a tool that is not delivered this is noted, not refused. Its generated crate asks for `futures` and `postgres-types` (§2.5).

**Replacement:** statements written by hand on `tokio-postgres`, and one test per statement that prepares it against the real database. That costs little if the statements of a module lie in one file.

### 3.3 `ciborium`: use with limits

Tried here with version 0.2.2: lengths of up to 2^63 that are only claimed lead to an allocation of at most 256 bytes and an error; 100,000 nested lists or tags end in `RecursionLimitExceeded`. But it **accepts** the number 1 written in nine bytes, a map with the same key twice, a list of open length, and bytes after the end of the value. For a signed statement each of these is a second form of the same content. Whoever reads a statement therefore writes the value again in the fixed form and refuses it when the bytes differ, and refuses rest bytes. The last release is of January 2024; the repository changed last in June 2026.

**Replacement:** a reader and writer of our own for the one fixed form of [proofs](../docs/contracts/proofs.md).

### 3.4 `testcontainers`: use with limits

Only under `[dev-dependencies]`. 201 crates, many with programs that run while building, only to start a container. **Replacement, and the better choice for new tests:** a helper of about 100 lines that calls `docker run` and waits for the port.

### 3.5 `hpke`: replace

Three reasons: its SECURITY.md says "I do NOT take private disclosures", so a weakness becomes public before a correction exists; one person maintains it; it brings a second set of ciphers (RustCrypto, `curve25519-dalek`) beside `aws-lc-rs`, against the row of the ADR that puts all cryptography there.

**Replacement, no new crate:** `rustls` 0.23 contains the base mode of RFC 9180 on top of `aws-lc-rs`, open to callers as `rustls::crypto::aws_lc_rs::hpke`. The suite of [security](../docs/security.md) §3, DHKEM(P-256, HKDF-SHA256) with HKDF-SHA256 and AES-256-GCM, is there as `DH_KEM_P256_HKDF_SHA256_AES_256`. Before its first use it must pass the test values of RFC 9180. It takes the private key as bytes; where the key lies in a key device, the device derives the shared value and neither library helps.

### 3.6 `spiffe`: use with limits

It reads only what the SPIRE agent of the same machine sends, not what a stranger sends. Limits: only the function `x509-source`; nothing for tokens and nothing for brokers; the certificates it delivers are checked again by `rustls`. 0.20.0 is one day old, and there were several changes that break callers in 2026.

**Replacement:** a client of our own for the one call `FetchX509SVID` on `tonic`, about 200 lines, once `tonic` has its row.

### 3.7 `typst`, `typst-pdf`: replace, or wait

Version 0.15.1 is the newest and fixes `quick-xml` 0.38.4 below it, with RUSTSEC-2026-0194 and RUSTSEC-2026-0195 open since June 2026. They are reached only by reading citation styles, which our papers do not use. It also brings `bincode`, `paste`, `rustybuzz`, `ttf-parser`, `unsafe-libyaml` and `yaml-rust`, all marked as unmaintained, and `roman-numerals-rs` under `0BSD OR CC0-1.0`, which the ADR does not allow. 276 crates are the largest tree of a program.

**Replacement:** `krilla` 0.8 (48 crates), the PDF writer that `typst-pdf` itself uses, with `parley` 0.14 (50 crates) for lines from right to left. Both trees passed `cargo-deny` on 2026-12-23; their check is in §2.5. The step is late in the plan: look first whether a release of `typst` without these points has appeared.

### 3.8 `object_store`: use with limits

Only the function `aws`. `make wallet-supply` refuses it as long as it brings `chrono` (RUSTSEC-2026-0543): the maintainer either accepts that by an entry under `ignore` in [deny.toml](../deny.toml), or waits for a version without it. `chrono` reads the dates in answers of the own object store only.

**Replacement:** a client of our own on `hyper` for put, get, head, delete and list with signatures by `aws-lc-rs`.

### 3.9 `jsonschema` and `quick-xml`: use with limits

- `jsonschema`: schemas come only from this repository, never from a request, and nothing is fetched. It brings `borrow-or-share` under `MIT-0` (MIT without the duty to name the author). The ADR does not list this licence, so `make wallet-supply` refuses it until the maintainer adds it. **Replacement:** types with `serde` that refuse unknown fields.
- `quick-xml`: never below 0.41; the size of a file is limited before it is read; a file with a document type is refused. **Replacement:** none better found; `use` stands for files of banks within these limits.

### 3.10 `image`, `zune-jpeg`, `hayro`, `calamine`: use with limits

All four read files that a stranger chose. Limits for each: only inside `worker`, in a process of its own for each file that has no network, no secrets and no database, with a fixed limit of memory and time, killed when it exceeds one; width, height and pages are checked before drawing; only the drawn picture or the read cells leave the process.

- `image`: only `jpeg` and `png`.
- `zune-jpeg`: only 0.5.15, whose files equal its repository. The commit that 0.5.17 names (`eea06300e1`) does not exist in the public repository, and its files differ from every one of the last 30 public states. A short reading of the difference showed nothing hostile; unverifiable is still not usable. `image` would choose 0.5.17 by itself: pin 0.5.15.
- `hayro`: its README says "there are still many ways to trigger timeouts and OOM errors". **Replacement, and the safer choice:** accept pictures only and no PDF from customers.
- `calamine`: never below 0.39.0. **Replacement:** accept `csv` only from companies.

### 3.11 `russh`, `russh-sftp`: replace

24 notices in 2026 alone, several before sign-in, for a program that talks to foreign servers. **Replacement:** the program `sftp` of OpenSSH, started as a process of its own by the connector `iso20022-file`, with a fixed list of host keys and arguments, never through a shell.

## 4. Conclusions for the documents

The maintainer approved the changes 1 to 3 on 2026-12-23. They stand in the ADR.

1. Rows that fell: `hpke`, `typst`, `typst-pdf`, `russh`, `russh-sftp`. In their place: HPKE of `rustls`; `krilla` with `parley`; the program `sftp` of OpenSSH.
2. Rows that were added: `tonic`, `tonic-prost`, `prost`; `buffa-types`, `protoc-gen-buffa`, `protoc-gen-buffa-packaging`; `futures`, `postgres-types`. Each of them, and `krilla` and `parley`, has its check in §2.5 and its line in [approved.toml](approved.toml).
3. Licences that were added: `MIT-0` (`jsonschema`), `Apache-2.0 WITH LLVM-exception` (`cornucopia`, only a tool).
4. The versions of the ADR were read one day before this check. Eight are younger than 14 days, and no older release has the same number: `tokio` 1.55, `connectrpc` and `connectrpc-codegen` 0.10, `aws-lc-rs` 1.20, `spiffe` 0.20, `cornucopia` 1.1, `jsonschema` 0.67, `quick-xml` 0.43. They cannot enter the store before the days given above.
5. SCR-101 compares with published weaknesses. RustSec alone would have missed both notices for `buffa`. `cargo-deny` reads only RustSec; the hourly comparison must read GitHub's database as well.

## 5. How to add or change a library

1. Its row in the ADR, its row here, its line in [approved.toml](approved.toml). The maintainer approves the row of the ADR.
2. `make wallet-supply-learn` adds the names of indirect crates to [known.toml](known.toml). Read what it adds: right repository, plausible publishers, no imitated name.
3. `make wallet-supply` refuses what is not approved, licences outside the list, sources other than crates.io, and published weaknesses.
4. `make wallet-store` fills `wallet/.store`. It refuses a version younger than 14 days and names the command for the newest one that may be used. `cargo update` chooses young versions, so run it after every change of a `Cargo.lock`.
5. `wallet/scripts/store.sh build <folder> <cargo arguments>` builds from the store alone, without a network, beside the normal build.

Still missing for SCR-105: the record that the difference to the version before was read (`cargo vet`).
