-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id, number, party_id, kind, state, result, case_no, case_id, created_at, decide_by,
    coalesce(decided_at > transaction_timestamp() - interval '30 days', false)
FROM trust.fraud_report WHERE id = ANY($1) ORDER BY number DESC
LIMIT 100
