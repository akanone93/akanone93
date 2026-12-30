-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE report.warehouse_batch SET attempts = attempts + 1, alerted = alerted OR $5,
    first_try = coalesce(first_try, timestamptz 'epoch' + $4::bigint * interval '1 millisecond')
WHERE day = $1::text::date AND data_set = $2 AND schema_version = $3 AND state = 'queued'
