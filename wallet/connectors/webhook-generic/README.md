<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Connector `webhook-generic`

Type of the [contract](../../docs/contracts/connector-types.md): `file_delivery`. It delivers a finished file to a server of a company or an authority as a signed notice (`ARC-073`).

It offers only `Deliver`. The notice names the file, its size and its hash and carries its content in Base64. The gate adds `webhook-id`, `webhook-timestamp` and `webhook-signature`; this connector holds no key and knows no address. `GetDelivery` is not offered, because a receiver of notices cannot be asked: a delivery without an answer is repeated with the same bytes and the same key.

It is a library of pure functions so far. The program around it, with certificates, configuration and the way to its gate, follows with the gate of the safety zone. Nothing here was tested against a real partner.
