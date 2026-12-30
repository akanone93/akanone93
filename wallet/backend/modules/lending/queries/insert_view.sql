-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO lending.guarantee_view (application_id, offer_version, content, view_hash,
    total_to_pay, liability, wait_seconds, documents_required, guarantee_ref)
SELECT s.j->>'application_id', (s.j->>'offer_version')::integer, s.j->>'content', '',
    (s.j->>'total_to_pay')::bigint, (s.j->>'liability')::bigint, (s.j->>'wait_seconds')::integer,
    s.j->'documents_required', s.j->>'guarantee_ref'
FROM (SELECT $1::text::jsonb AS j) AS s
ON CONFLICT (application_id, offer_version) DO NOTHING
