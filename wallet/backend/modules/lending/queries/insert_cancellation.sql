-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO lending.cancellation (loan_id, notice_on, return_by, principal, fee_back,
    interest, total)
SELECT s.j->>'loan_id', (s.j->>'notice_on')::date, (s.j->>'return_by')::date,
    (s.j->>'principal')::bigint, (s.j->>'fee_back')::bigint, (s.j->>'interest')::bigint,
    (s.j->>'total')::bigint
FROM (SELECT $1::text::jsonb AS j) AS s
