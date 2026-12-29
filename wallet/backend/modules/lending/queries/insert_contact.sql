-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO lending.contact (loan_id, staff, kind, outcome, note_ref, reason)
SELECT r.loan_id, r.staff, r.kind, r.outcome, r.note_ref, r.reason
FROM jsonb_to_record($1::text::jsonb) AS r (loan_id text, staff text, kind text, outcome text,
    note_ref text, reason text)
RETURNING id::text
