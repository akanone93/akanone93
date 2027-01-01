<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Answers of the outside party

The questions of [§13.2](../../../docs/contracts/connectors.md) need a real partner and are open. Until one answers, the connector takes the published standard and the most careful meaning:

- The host names the card by its own reference in field 102. The number in field 2 is never handed on. What is not understood is declined with `05`, never approved.
- No answer, a late answer or an answer that cannot be read proves nothing. The request stays unknown until an enquiry or a statement decides it.
