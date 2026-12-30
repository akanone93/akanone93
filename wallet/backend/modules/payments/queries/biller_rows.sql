-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT b.id, b.details, b.source, b.state FROM payment.biller b
WHERE ($1::text IS NULL OR b.category = $1) AND ($2::text IS NULL OR b.region = $2)
    AND ($3::text IS NULL OR b.kind = $3) AND ($4 OR b.state <> 'stopped')
ORDER BY b.id LIMIT 2000
