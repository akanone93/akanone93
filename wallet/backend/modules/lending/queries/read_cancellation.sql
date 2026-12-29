-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT c.total, c.return_by::text, c.state FROM lending.cancellation AS c
WHERE c.loan_id = $1 ORDER BY c.notice_on DESC LIMIT 1
