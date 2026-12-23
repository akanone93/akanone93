# W-0012 Proprietary licence for everything in `wallet/`

**Status:** Accepted, 2026-12-22. The licence text is a draft for legal review.

## Context

The repository uses Apache-2.0 by default and AGPL-3.0 for the platform's server and Studio. The wallet system and its documents are not public.

## Decision

1. Every file in `wallet/` and `coordination/` is under `LicenseRef-Wallet-Proprietary`, set in `REUSE.toml`.
2. No file from an AGPL part of the platform is copied into `wallet/` or linked into its programs. Code from Apache-2.0 parts may be used with its notice.
3. A check in CI refuses an AGPL dependency or import in `wallet/`.
4. If a part is made public later, its licence changes by a new record.

## Consequences

- The wallet system talks to the platform server over the network and never links its code. The packages for the app and the command-line tool are Apache-2.0 and may be used.
- The operations portal does not reuse Studio's source code. Shared ideas are built again in `wallet/portal/kit`.
- The repository must stay private as long as it contains these folders.

## Alternatives considered

| Alternative | Reason against |
|---|---|
| The commercial licence of `ee/` | Written for a different purpose: visible source and a licence file |
