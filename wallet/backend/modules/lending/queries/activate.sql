-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.loan AS l SET state = 'active', movement_id = $2, disbursed_on = $3::text::date,
    schedule = $4::text::jsonb
WHERE l.id = $1 AND l.state = 'disbursing'
