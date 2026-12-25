-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT report_id, movement_id, payee_id, amount, currency FROM trust.report_payment
WHERE report_id = ANY($1) ORDER BY report_id, movement_id
LIMIT 1000
