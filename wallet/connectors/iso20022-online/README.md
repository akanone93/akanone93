<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Connector `iso20022-online`

Type of the [contract](../../docs/contracts/connector-types.md): `payment_network`. It sends one payment as `pacs.008`, reads its state from `pacs.002` and asks about it with `pacs.028`.

It reads money that arrives (`pacs.008`), money that comes back (`pacs.004`) and states that the network tells by itself. Name check, aliases and recalls are not offered yet.

It is a library of pure functions so far. The program around it, with certificates, configuration and the way to its gate, follows with the gate of the safety zone. Nothing here was tested against a real partner.
