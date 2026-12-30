-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.code_block
SET looked_by = $2, looked_at = transaction_timestamp(), reason = $3
WHERE staff = $1 AND looked_at IS NULL
