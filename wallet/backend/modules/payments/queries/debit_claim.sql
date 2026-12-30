-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.debit SET claimed_on = (to_timestamp($3::bigint / 1000.0) AT TIME ZONE 'UTC')::date
WHERE id = $1 AND party_id = $2 AND state = 'executed' AND claimed_on IS NULL
    AND reclaim_until >= (to_timestamp($3::bigint / 1000.0) AT TIME ZONE 'UTC')::date
