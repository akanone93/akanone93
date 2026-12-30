-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.creation AS c SET state = $2, provider_ref = nullif($3, ''),
    lines = nullif($4, '')::jsonb
WHERE c.loan_id = $1 AND c.sent AND c.state = 'waiting'
