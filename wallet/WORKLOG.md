# Work Log of the Wallet System

State of the work for the next session. Status of single requirements is only in the requirement rows.

## Focus

| Item | Value |
|---|---|
| Stage | Specification written, implementation not started |
| Next | Wave 0 of [docs/build-plan.md](docs/build-plan.md), after the maintainer has decided the open points below |

## Claims

A session claims a package here before it starts and removes the line when the package is merged.

| Package | Branch | Since | Note |
|---|---|---|---|

## Waiting for the maintainer

| # | Point | Where |
|---|---|---|
| 1 | Approve the list of dependencies for Rust, tests, services and portals | [ADR W-0013](docs/adr/w-0013-dependencies.md) |
| 2 | Legal review of the licence text | [ADR W-0012](docs/adr/w-0012-proprietary-licence.md) |
| 3 | Decide on the requests to the platform sessions; CR-0009 changes a signing rule of the platform (`SEC-028`, `SEC-032`), CR-0006 the purpose of its payments phase | [../coordination/README.md](../coordination/README.md) |
| 4 | Name a compliance contact for the legal values of both countries | [docs/countries/README.md](docs/countries/README.md) |

## Requests between modules

| From package | To module | Need | State |
|---|---|---|---|

## Notes

Latest ten, newest first; older notes move unchanged to `WORKLOG-archive.md`.

### 2026-12-22 — Whole system designed against a break-in

- Decisions of the maintainer: the new backend is written in Rust; the plugin platform stays in Go and is a neutral tool; device trust and confirmation on the phone stay in the platform; everything else is new and part of the wallet system; an uploaded architecture of a payment switch is the measure for security.
- Written: ADR W-0014 to W-0018, architecture, proofs, guard, watch, staff, breach analysis, recovery, contract with the platform, Rust standards; all other files adapted.
- Changed requests to the platform: CR-0003 and CR-0004 withdrawn, CR-0005 to CR-0008 made neutral, CR-0009 to CR-0011 new.

### 2026-12-22 — Specification version 0.1.0

- Written: overview, principles, architecture, conventions, module map, contracts, all module files, country packs, quality, security, testing, portal standard with extensions, build plan, decision records, requests to the platform.
- Nothing is implemented. All requirement rows are `SPEC`.
- Values for the two countries come from public sources where the table says so. None has been confirmed by a compliance officer.
