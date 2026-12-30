-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.cancellation SET state = 'done', movement_id = $2
WHERE loan_id = $1 AND total = $3 AND return_by >= $4::text::date AND state IN ('open', 'lapsed')
    AND notice_on = (SELECT max(n.notice_on) FROM lending.cancellation AS n WHERE n.loan_id = $1)
