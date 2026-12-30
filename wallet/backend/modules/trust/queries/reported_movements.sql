-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.movement_id FROM trust.fraud_report AS r
JOIN trust.report_payment AS p ON p.report_id = r.id
WHERE r.created_at >= coalesce($1::text::date, current_date - 7)
ORDER BY p.movement_id LIMIT 5001
