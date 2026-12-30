-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.deception_due SET done_at = transaction_timestamp()
WHERE id = $1 AND done_at IS NULL
