-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.auto_run SET amount = $2, noticed_on = $3::text::date, pay_date = $3::text::date + $4::int
WHERE id = $1 AND state = 'noticed' AND amount < $2
RETURNING to_char(pay_date, 'YYYY-MM-DD')
