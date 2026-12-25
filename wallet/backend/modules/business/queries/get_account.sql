-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_strip_nulls(jsonb_build_object('account', jsonb_build_object('accountId', a.id, 'partyId', a.party_id,
        'mode', 'BUSINESS_MODE_' || upper(a.mode),
        'state', 'BUSINESS_ACCOUNT_STATE_' || upper(a.state), 'walletIds', to_jsonb(a.wallet_ids),
        'ownerIds', to_jsonb(a.owner_ids), 'etag', a.etag,
        'alertFloor', NULL),
    'options', '[]'::jsonb, 'rulesVersion', a.rules_version, 'attention', '[]'::jsonb))::text
FROM business.account a WHERE a.id = $1
LIMIT 1
