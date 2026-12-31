<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# 0146. An institution can take a typed secret itself, before the ussd role

- **Status:** Accepted (maintainer, 2026-12-31, "as recommended": CR-0007 D1 to D3, readiness decision D-06)
- **Date:** 2026-12-31
- **Requirements:** `USSD-020`, `USSD-021`

## Context

`USSD-021` seals a PIN inside the `ussd` role. The role is a large program: it renders pages, holds
sessions and talks to many systems. Whoever breaks into it reads every PIN from then on, and can
show a page that asks for a PIN for one thing and use it for another.

## Decision

1. **`plux-ussd-gateway`** is an optional program in which the operator's line ends. It seals the
   digits to the application's key before anything else happens with them. `USSD-021` stays for
   installations without it, unchanged.
2. **It writes the page of a secret itself**, from the content of ADR-0145 and an approved text
   pack, and compares. It refuses any other page that names a secret. A role that was taken over can
   therefore neither show another page nor use a PIN for something its owner has not read.
3. **The text pack is a published format** of the platform, signed with the key of the release
   metadata. Its form is the one the first user, the wallet system, already reads.
4. **It signs what it saw**: that a number has dialled, and that a secret was typed. The type and
   further fixed members of the statement are set by the institution, so that it fits a key register
   that exists already.
5. **HPKE from the standard library** seals. The envelope of `USSD-021` is older than that library's
   HPKE and stays, because delegates exist for it.
6. **The gateway keeps nothing.** Sessions are in memory. After a restart, the history that some
   operators send is dropped, because it may hold a PIN of the lost session.
7. **The application can end the running sessions of a person** (`EndUssdSessions`, with the
   permission `ussd.sessions.end`). It writes a mark into the shared cache under the keyed hash of
   the number; the role looks for it with every reply and does not go on when it cannot. This holds
   with and without the gateway.

## Consequences

- The contract is in [ussd-gateway.md](../reference/ussd-gateway.md); its vectors are read by the
  gateway, and an application in another language tests against the same files.
- The gateway links the operators' adapters of the server, so it is AGPL-3.0-only like them. An
  application needs none of its code.
- A plugin that asks for a secret through the gateway needs the translations of
  `confirm-text.…` in every language; the compiler checks them and the length of the pages.
- An operator that takes pages shorter than 182 characters or 70 in UCS-2 cannot be connected.

## Alternatives

- **A relay of the application** in front of the operator, as the wallet first planned. Every
  institution would write the protocols of the operators again.
- **Hardware isolation of the present role.** It protects memory, and not against a page that asks
  for the PIN under a false name.
