<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Connector `screening-http`

Type of the [contract](../../docs/contracts/connector-types.md): `screening`. It compares a person with lists of sanctions and of exposed persons over HTTPS with JSON.

It offers only `ScreenParty`. Payments, single entries and the callbacks are not offered yet.

It is a library of pure functions so far. The program around it, with certificates, configuration and the way to its gate, follows with the gate of the safety zone. Nothing here was tested against a real partner.
