<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Connector `sms-http`

Type of the [contract](../../docs/contracts/connector-types.md): `message_delivery`. It sends one SMS over HTTPS with JSON (`Send`) and asks for its state (`GetStatus`).

It sends no push, email or voice and reads no delivery report yet.

The library is made of pure functions. The program `connector-sms-http` around it takes calls of `wallet-connector` alone, holds no key and no address, and hands every message to its gate. The gate itself is part of the safety zone and does not exist yet; the tests play it. Nothing here was tested against a real partner.
