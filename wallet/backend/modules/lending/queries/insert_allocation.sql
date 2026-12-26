-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO lending.allocation (movement_id, loan_id, currency, amount, costs, penalty,
    interest, principal, excess, effective_date, source_ref, recovery)
SELECT s.j->>'movement_id', s.j->>'loan_id', s.j->>'currency', (s.j->>'amount')::bigint,
    (s.j->>'costs')::bigint, (s.j->>'penalty')::bigint, (s.j->>'interest')::bigint,
    (s.j->>'principal')::bigint, (s.j->>'excess')::bigint, (s.j->>'effective_date')::date,
    s.j->>'source_ref', (s.j->>'recovery')::boolean
FROM (SELECT $1::text::jsonb AS j) AS s
