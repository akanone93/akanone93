<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# W-0036 Modules of one program call each other inside it

**Status:** Accepted. It adds no right: the [module map](../module-map.md) decides as before.

## Context

The part `people` runs `parties` and `consent`, each with its own database role, server and records. `consent` has to ask `parties` for the age and the guardians of a person (`CNS-073`), and later for export and erasure (`CNS-045`, `CNS-051`). No program accepts a connection that names itself, and that stays so. Without a way inside, `consent` knew no age and refused every consent.

## Options

1. Let a program connect to itself. It would open the network of the program to its own certificate, which a stolen one could use too.
2. Call the module as a library. The purposes, limits, stop orders and records of the server would be missing.
3. A way through the memory of the program to the server of the other module.

## Decision

Option 3. `kit_program::inside::way` gives two ends. The calling module takes one with `Asking::beside`, the server of the called module takes the other with `Common::inside`. The server handles such a call like every other one: module map, purpose without a person (`ARC-088`), pass of a person (`ARC-087`), limits, stop orders and records. Only TLS and the certificate are missing, because no byte leaves the program.

A connection from the network can never be told as one from inside: the server marks it where it is made.

## Consequences

- One interface and one set of checks for both forms (`ARC-009`).
- What `consent` asks needs lines in the file `purposes` of `people`, such as `party.Get consent consent.Give <per minute> partyId,data`.
- The modules of `engine` keep their calls in one transaction; this way is not for them.
