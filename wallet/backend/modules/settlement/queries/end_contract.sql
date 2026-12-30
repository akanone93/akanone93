-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE settlement.counterparty SET ended_at = transaction_timestamp()
WHERE counterparty = $1 AND currency = $2 AND ended_at IS NULL
