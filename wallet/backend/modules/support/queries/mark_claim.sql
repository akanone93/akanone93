-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.complaint SET claim_alerted_at = transaction_timestamp()
WHERE id = ANY ($1) AND claim_alerted_at IS NULL
