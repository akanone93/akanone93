-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_build_object('paidPlaces', CASE WHEN $2::boolean THEN coalesce((
    SELECT jsonb_agg(f.place) FROM (SELECT jsonb_strip_nulls(jsonb_build_object(
        'miniAppId', x.mini_app_id, 'category', nullif(x.category, ''),
        'startsAt', to_char(x.starts_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
        'endsAt', to_char(x.ends_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
        'etag', x.etag)) AS place
    FROM market.mini_app AS a JOIN market.paid_place AS x ON x.mini_app_id = a.id
    WHERE a.partner_id = p.id ORDER BY x.mini_app_id, x.category LIMIT 1000) AS f),
    '[]'::jsonb) ELSE '[]'::jsonb END,
    'partner', jsonb_strip_nulls(jsonb_build_object(
    'partnerId', p.id, 'partyId', p.party_id,
    'state', 'MARKET_PARTNER_STATE_' || upper(p.state),
    'contractRef', p.contract_ref, 'dpaRef', p.dpa_ref,
    'incidentContactsRef', p.incident_contacts_ref,
    'complaintChannelRef', p.complaint_channel_ref, 'contactRef', p.contact_ref,
    'serviceLevels', CASE WHEN p.level_availability IS NOT NULL THEN jsonb_build_object(
        'availability', jsonb_build_object('value', p.level_availability),
        'errors', jsonb_build_object('value', p.level_errors),
        'paymentSuccess', jsonb_build_object('value', p.level_success),
        'complaints', p.level_complaints::text) END, 'shopId', p.shop_id,
    'limits', CASE WHEN p.currency IS NOT NULL THEN jsonb_build_object(
        'perPayment', jsonb_build_object('currencyCode', p.currency,
            'minorUnits', p.limit_payment::text),
        'perDay', jsonb_build_object('currencyCode', p.currency, 'minorUnits', p.limit_day::text),
        'perMandate', jsonb_build_object('currencyCode', p.currency,
            'minorUnits', p.limit_mandate::text)) END,
    'feeCode', p.fee_code, 'openingHours', p.opening_hours::jsonb,
    'reviewedAt', to_char(p.reviewed_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    'nextReview', to_char(p.next_review AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    'miniApps', coalesce((SELECT jsonb_agg(jsonb_build_object('miniAppId', a.id,
            'kind', 'MARKET_MINI_APP_KIND_' || upper(a.kind),
            'stopped', cardinality(a.stoppers) > 0) ORDER BY a.id)
        FROM market.mini_app AS a WHERE a.partner_id = p.id), '[]'::jsonb),
    'keys', coalesce((SELECT jsonb_agg(jsonb_strip_nulls(jsonb_build_object(
            'fingerprint', k.fingerprint,
            'environment', 'MARKET_KEY_ENVIRONMENT_' || upper(k.environment),
            'addedAt', to_char(k.added_at AT TIME ZONE 'UTC',
                'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
            'lastUsedAt', to_char(k.last_used_at AT TIME ZONE 'UTC',
                'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
            'endedAt', to_char(k.ended_at AT TIME ZONE 'UTC',
                'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'))) ORDER BY k.added_at, k.fingerprint)
        FROM market.partner_key AS k WHERE k.partner_id = p.id), '[]'::jsonb))))::text
FROM market.partner AS p WHERE p.id = $1
LIMIT 1
