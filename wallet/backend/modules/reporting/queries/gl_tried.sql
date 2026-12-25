-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE report.gl_delivery SET attempts = attempts + 1, alerted = alerted OR $3,
    first_try = coalesce(first_try, timestamptz 'epoch' + $2::bigint * interval '1 millisecond')
WHERE business_date = $1::text::date AND state = 'queued'
