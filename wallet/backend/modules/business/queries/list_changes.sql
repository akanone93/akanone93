-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH page AS (SELECT c.id, c.account_id, c.kind, c.item, c.payload, c.content_hash, c.proposer, c.state,
        c.asked_at, c.effective_at FROM business.change c
    WHERE c.account_id = $1 AND (c.state = 'waiting'
            OR c.asked_at > transaction_timestamp() - interval '90 days')
        AND c.id::text > coalesce($2, '')
    ORDER BY c.id::text LIMIT 101),
shown AS (SELECT id, account_id, kind, item, payload, content_hash, proposer, state,
    asked_at, effective_at FROM page ORDER BY id::text LIMIT 100)
SELECT jsonb_strip_nulls(jsonb_build_object('changes', coalesce((SELECT jsonb_agg(
        jsonb_build_object('changeId', s.id, 'kind', 'BUSINESS_CHANGE_KIND_' || upper(s.kind),
            'state', 'BUSINESS_CHANGE_STATE_' || upper(s.state), 'proposerId', s.proposer,
            'contentHash', s.content_hash,
            'askedAt', to_char(s.asked_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
            'effectiveAt', to_char(s.effective_at AT TIME ZONE 'UTC',
                'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
            'user', CASE WHEN s.kind IN ('user_add', 'user_change', 'user_remove') THEN jsonb_build_object('partyId', s.item,
                'state', 'BUSINESS_USER_STATE_' || upper(coalesce(m.state, 'invited')),
                'group', 'BUSINESS_GROUP_' || upper(s.payload ->> 'group'),
                'rights', coalesce(s.payload -> 'rights', m.rights, '[]'::jsonb),
                'administer', coalesce((s.payload ->> 'administer')::boolean, m.administer, false),
                'external', coalesce((s.payload ->> 'external')::boolean, m.external, false)) END,
            -- What the proposed rules would have asked for, for the second person (BUS-025).
            'trial', CASE WHEN s.kind = 'rules' AND s.state = 'waiting' THEN
                business.try_rules(s.account_id, s.payload -> 'rules', '[]'::jsonb,
                    jsonb_path_query_first(s.payload,
                        '$.rules[*].amountFrom.currencyCode') #>> '{}') END)
        ORDER BY s.id::text)
        FROM shown s LEFT JOIN business.member m
            ON m.account_id = s.account_id AND m.party_id = s.item), '[]'::jsonb),
    'nextPageToken', CASE WHEN (SELECT count(*) FROM page) > 100
        THEN (SELECT max(id::text) FROM shown) END,
    'asOf', to_char(transaction_timestamp() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')))::text
LIMIT 1
