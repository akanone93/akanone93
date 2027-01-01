<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Answers of the outside party

The questions of [§13.2](../../../docs/contracts/connectors.md) need a real partner and are open. Until one answers, the connector takes the most careful meaning:

- A status from 200 to 299 is the receipt. Every other one, a redirect included, is none, and the file is delivered again or refused as the contract says.
- The text of the receiver is kept only if it is short and plain. It decides nothing.
