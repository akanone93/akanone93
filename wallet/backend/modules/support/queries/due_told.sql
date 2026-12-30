-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.deception_due SET told_at = transaction_timestamp()
WHERE id = $1 AND told_at IS NULL
