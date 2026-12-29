-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO lending.penalty (loan_id, number, business_date, base, cap, fraction, amount, total,
    correction, charity)
SELECT r.loan_id, 1 + (SELECT count(*)::integer FROM lending.penalty AS p WHERE p.loan_id = r.loan_id),
    r.business_date, r.base, r.cap, r.fraction::numeric, r.amount, r.total, r.correction, r.charity
FROM jsonb_to_record($1::text::jsonb) AS r (loan_id text, business_date date, base bigint,
    cap bigint, fraction text, amount bigint, total bigint, correction boolean, charity boolean)
