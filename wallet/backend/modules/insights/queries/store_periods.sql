-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO insight.budget_period AS p (budget_id, start_date, end_date, party_id,
    consent_no, base, carried, spent, alerted_80, alerted_100)
SELECT u.budget::uuid, u.start::date, u.stop::date, $1, $2, u.base, u.carried, u.spent,
    u.a80, u.a100
FROM unnest($3::text[], $4::text[], $5::text[], $6::bigint[], $7::bigint[], $8::bigint[],
    $9::boolean[], $10::boolean[]) AS u (budget, start, stop, base, carried, spent, a80, a100)
ON CONFLICT (budget_id, start_date) DO UPDATE SET base = excluded.base,
    carried = excluded.carried, spent = excluded.spent, consent_no = excluded.consent_no,
    alerted_80 = p.alerted_80 OR excluded.alerted_80,
    alerted_100 = p.alerted_100 OR excluded.alerted_100
