-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT json_build_object('application_id', g.application_id,
    'offer_version', g.offer_version, 'borrower', g.borrower,
    'guarantor', g.guarantor_party_id,
    'state', CASE WHEN g.state = 'invited'
        AND NOT lending.offer_stands(g.application_id, g.offer_version)
        THEN 'lapsed' ELSE g.state END,
    'opened', g.opened, 'required', v.documents_required,
    'ready', coalesce(g.viewed_at + make_interval(secs => v.wait_seconds)
        <= transaction_timestamp() AND g.opened @> v.documents_required, false),
    'accept_from', to_char((g.viewed_at + make_interval(secs => v.wait_seconds))
        AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    'content', v.content, 'view_hash', v.view_hash)::text
FROM lending.guarantee AS g
    JOIN lending.guarantee_view AS v USING (application_id, offer_version)
WHERE g.id = $1::text::uuid
LIMIT 1
