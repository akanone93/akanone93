-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT (to_jsonb(r) || jsonb_build_object('party', s.party_id, 'schedule_state', s.state,
    'runs', s.mandate_active, 'schedule_payee', s.payee_id, 'schedule_mandate', s.mandate_id,
    'schedule_amount', s.amount, 'schedule_rule', s.day_rule, 'schedule_target', s.target_ref, 'currency', s.currency))::text
FROM transfer.schedule_run r JOIN transfer.schedule s ON s.id = r.schedule_id
WHERE r.schedule_id = $1 AND r.number = $2
LIMIT 1
