-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_build_object('totals', savings.interest_totals($1, $2),
    'last', (SELECT max(d.business_date) FROM savings.interest_day AS d
        WHERE d.subject_id = $1))::text
LIMIT 1
