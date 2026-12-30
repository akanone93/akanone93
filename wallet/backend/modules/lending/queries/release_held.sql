-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.allowance AS a SET state = 'open', released_by = $4, second_by = $5
WHERE a.business_date = $1::text::date AND a.currency = $2 AND a.change = $3 AND a.state = 'held'
