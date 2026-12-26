-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH page AS (SELECT m.party_id, m.relation_id, m.state, m.approval_group, m.rights, m.administer,
        m.external FROM business.member m
    WHERE m.account_id = $1 AND m.party_id > coalesce($2, '')
    ORDER BY m.party_id LIMIT 101),
shown AS (SELECT party_id, relation_id, state, approval_group, rights, administer,
    external FROM page ORDER BY party_id LIMIT 100)
SELECT jsonb_strip_nulls(jsonb_build_object('users', coalesce((SELECT jsonb_agg(
        jsonb_build_object('partyId', s.party_id, 'relationId', s.relation_id,
            'state', 'BUSINESS_USER_STATE_' || upper(s.state),
            'group', 'BUSINESS_GROUP_' || upper(s.approval_group), 'rights', s.rights,
            'administer', s.administer, 'external', s.external) ORDER BY s.party_id)
        FROM shown s), '[]'::jsonb),
    'nextPageToken', CASE WHEN (SELECT count(*) FROM page) > 100
        THEN (SELECT max(party_id) FROM shown) END,
    'asOf', to_char(transaction_timestamp() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')))::text
LIMIT 1
