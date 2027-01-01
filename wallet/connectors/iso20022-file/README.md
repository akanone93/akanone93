<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Connector `iso20022-file`

Type of the [contract](../../docs/contracts/connector-types.md): `core_banking (files)`. It reads `camt.053` and MT940 as `account_statement` and `pain.002` as `payment_status`.

The writer of a `payment_file` as `pain.001` is `write_file` of `kit-formats`; it is not joined here yet.

It is a library of pure functions so far. The program around it, with certificates, configuration and the way to its gate, follows with the gate of the safety zone. Nothing here was tested against a real partner.
