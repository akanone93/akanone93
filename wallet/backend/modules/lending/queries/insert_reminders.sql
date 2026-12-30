-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO lending.reminder (loan_id, anchor, step)
SELECT r.id, r.anchor, r.step
FROM jsonb_to_recordset($1::text::jsonb) AS r (id text, anchor date, step integer)
WHERE r.step IS NOT NULL
ON CONFLICT DO NOTHING RETURNING loan_id
