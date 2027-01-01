<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Connector `sms-http`

Type of the [contract](../../docs/contracts/connector-types.md): `message_delivery`. It sends one SMS over HTTPS with JSON and asks for its state.

It sends no push, email or voice and reads no delivery report yet.

It is a library of pure functions so far. The program around it, with certificates, configuration and the way to its gate, follows with the gate of the safety zone. Nothing here was tested against a real partner.
