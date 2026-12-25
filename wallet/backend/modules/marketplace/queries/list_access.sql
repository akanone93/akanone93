-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_build_object('partnerId', a.partner_id, 'customerNo', a.customer_no,
    'scopes', ARRAY(SELECT DISTINCT 'MARKET_SCOPE_' || upper(s.scope)
        FROM market.access_scope AS s WHERE s.party_id = a.party_id
            AND s.partner_id = a.partner_id AND s.ended_at IS NULL ORDER BY 1),
    'since', to_char(a.since AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    'mandateIds', '[]'::jsonb)::text
FROM market.access AS a
WHERE a.party_id = $1 AND EXISTS (SELECT 1 FROM market.access_scope AS s
    WHERE s.party_id = a.party_id AND s.partner_id = a.partner_id AND s.ended_at IS NULL)
ORDER BY a.partner_id LIMIT 100
