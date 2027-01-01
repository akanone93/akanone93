<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Connector `screening-http`

Type of the [contract](../../docs/contracts/connector-types.md): `screening`. It compares persons and payments with lists of sanctions and of exposed persons over HTTPS with JSON.

It offers `ScreenParty`, `ScreenPayment` and `GetListEntry`. Its callbacks are not offered yet.

The library is made of pure functions. The program `connector-screening-http` around it takes calls of `wallet-connector` alone, holds no key and no address, and hands every message to its gate. The gate itself is part of the safety zone and does not exist yet; the tests play it. Nothing here was tested against a real partner.
