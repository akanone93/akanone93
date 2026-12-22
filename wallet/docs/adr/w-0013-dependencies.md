# W-0013 Allowed dependencies

**Status:** Proposed. §1 and §2 repeat what the platform already approved. The additions in §3 need the maintainer's approval before use.

## Context

The platform allows only listed dependencies ([dependencies](../../../docs/engineering/dependencies.md)). The wallet system follows the same rule.

## Decision

### 1. Backend (Go), already approved in the platform

Standard library, `connectrpc.com/connect`, `google.golang.org/protobuf`, `github.com/jackc/pgx/v5`, `github.com/riverqueue/river`, `github.com/aws/aws-sdk-go-v2` (object storage), OpenTelemetry, Prometheus client, `github.com/go-jose/go-jose/v4`, `github.com/santhosh-tekuri/jsonschema/v6`, `sigs.k8s.io/yaml`, `golang.org/x/crypto`, `golang.org/x/text`, `pgregory.net/rapid` (tests). `github.com/miekg/pkcs11` only in the separate helper program for hardware devices.

HPKE for the sealed PIN uses `crypto/hpke` of the standard library. Load tests use k6 in CI, as the platform does.

### 2. App (Dart), already approved in the platform

The packages of the platform and their dependencies. `wallet_identity` adds no third-party package: secure storage, keys, biometrics and the sealing of the PIN use the interfaces of Android and iOS through native code in the package.

### 3. Additions that need approval

| Package | Where | Need |
|---|---|---|
| React, React Router, Tailwind CSS, Base UI, TanStack Query, Zustand, Framer Motion, Lucide, cmdk, IBM Plex fonts | `wallet/portal/` | Fixed by the supplied portal standard |
| TanStack Table and TanStack Virtual | `wallet/portal/` | Tables of 10,000 rows (`QLT-009`) |
| A PDF writer for Go, chosen by a small comparison of maintained, permissively licensed libraries | `worker` | Receipts, statements and letters with embedded fonts and right-to-left text |
| An SFTP client for Go (`github.com/pkg/sftp`, BSD-2-Clause) | Connector `iso20022-file` only | Statement and payment files |

### 4. Rules

- A new dependency needs a row here, its licence, its maintenance state, and the reason why the standard library does not suffice.
- Versions are pinned. Updates run the full suite.
- Nothing under AGPL, GPL or a source-available licence.

## Consequences

Most of the backend has no new dependency. Work packages for the portals, documents and the file connector wait for the approval of §3.

## Alternatives considered

| Alternative | Reason against |
|---|---|
| Money, rule-engine and workflow libraries | The needed parts are small, must be fully understood, and are covered by own property tests |
