-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_build_object('miniAppId', v.mini_app_id,
    'versionNumber', v.number, 'revision', v.revision,
    'state', 'MARKET_VERSION_STATE_' || upper(v.state),
    'form', jsonb_strip_nulls(jsonb_build_object('artifact', v.artifact,
        'scopes', ARRAY(SELECT 'MARKET_SCOPE_' || upper(s) FROM unnest(v.scopes) AS s),
        'capabilities', v.capabilities, 'addresses', v.addresses, 'ageLimit', v.age_limit,
        'categories', v.categories, 'openingHours', v.opening_hours::jsonb, 'link', v.link)),
    'checks', ARRAY(SELECT jsonb_build_object(
        'check', 'MARKET_AUTOMATIC_CHECK_' || upper(c), 'passed', true)
        FROM unnest(v.checks) AS c),
    'checklist', ARRAY(SELECT jsonb_build_object(
        'item', 'MARKET_CHECK_ITEM_' || upper(split_part(i, ':', 1)),
        'passed', split_part(i, ':', 2) = 'pass') FROM unnest(v.checklist) AS i),
    'reasonCodes', v.reason_codes,
    'rolloutShare', jsonb_build_object('value', v.rollout_share))::text
FROM market.version AS v WHERE v.mini_app_id = $1 ORDER BY v.number DESC LIMIT 1000
