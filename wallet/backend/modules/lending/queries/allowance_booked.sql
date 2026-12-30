-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.allowance AS a SET state = 'booked'
WHERE a.business_date = $1::text::date AND a.currency = $2 AND a.state = 'open'
