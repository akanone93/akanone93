-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE lending.application AS a SET amount_minor = (s.j->>'amount')::bigint,
    term = (s.j->>'term')::integer, purpose_code = s.j->>'purpose_code',
    payout_target = s.j->>'payout_target', answers = s.j->'answers',
    document_refs = s.j->'document_refs', missing_documents = s.j->'missing_documents',
    reason_codes = s.j->'reason_codes', saved_steps = (s.j->>'saved_steps')::integer,
    data_confirmed = (s.j->>'data_confirmed')::boolean, state = s.j->>'state'
FROM (SELECT $1::text::jsonb AS j) AS s
WHERE a.id = s.j->>'id' AND a.version = (s.j->>'version')::integer
