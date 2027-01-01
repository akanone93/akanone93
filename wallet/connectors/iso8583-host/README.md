<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Connector `iso8583-host`

Type of the [contract](../../docs/contracts/connector-types.md): `card_processor (card traffic)`. It reads questions, reports and reversals of a card host in ISO 8583 and writes the answers.

It issues and blocks no card. It reads the plain form with printable fields; a host with another layout brings its own table.

It is a library of pure functions so far. The program around it, with certificates, configuration and the way to its gate, follows with the gate of the safety zone. Nothing here was tested against a real partner.
