-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE migration.export SET state = 'confirmed', confirmation_hash = $2, confirmed_by = $3,
    second_by = $4, retention_until = to_timestamp($5::bigint / 1000.0)
WHERE id = $1 AND state = 'delivered'
    AND to_timestamp($5::bigint / 1000.0) <= transaction_timestamp()
RETURNING true
