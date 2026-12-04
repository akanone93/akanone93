<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# 0116. Format rules are not registry limits

- **Status:** Accepted (maintainer decision, 2026-12-04, systematic audit finding AUD-DUP-03)
- **Date:** 2026-12-04
- **Requirements:** LIM-001, SRV-062, ANL-010

## Context and problem

`LIM-001` asks every limit to be read from the registry, never hard-coded. The audit found server bounds written as Go
constants: a notification's title and body, a telemetry event's field size and count, but also a security key's label,
a password's length, a link's length and a name's length. Some of these are quotas an operator may want to tune; others
are part of the data's form and would only add settings nobody changes.

## Decision drivers

- Operators tune what costs storage or delivery; the registry should hold exactly that.
- A registry entry is generated into the server, runtime and Studio, documented and tested: each one has a cost.
- No rule may be left open to reading: the requirement says which bounds may stay in code.

## Considered options

1. Move every bound into the registry.
2. Move the tunable ones and state in `LIM-001` that format rules may stay in code.
3. Leave the code as it is.

## Decision

Option 2. `notifications.titleBytes`, `notifications.bodyBytes`, `telemetry.fieldBytes` and
`telemetry.fieldsPerEvent` join the registry with their former values as defaults. `LIM-001` now says that a format
rule — a bound the form of a value defines (the length of a key, name, label, password or link), not a quota on size,
count or rate — is not a limit and may stay in code beside its check.

## Consequences

- An installation can tighten a notification's text and a telemetry event's fields like any other limit.
- The password, label, link and name bounds stay where they are checked; a reviewer asks "quota or form?" for a new one.
- Option 1 was rejected for its cost; option 3 because it left the requirement broken.
