-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.id, p.party_id, jsonb_strip_nulls(jsonb_build_object('miniAppId', a.id,
    'partnerId', p.id, 'partnerName', '-', 'ageLimit', v.age_limit,
    'openingHours', v.opening_hours::jsonb, 'link', v.link, 'paid', false,
    'categories', v.categories, 'contactRef', p.contact_ref,
    'complaintChannelRef', p.complaint_channel_ref))::text
FROM market.mini_app AS a
JOIN market.partner AS p ON p.id = a.partner_id AND p.state = 'active'
JOIN market.version AS v ON v.mini_app_id = a.id AND v.state = 'live'
WHERE cardinality(a.stoppers) = 0
    AND ($1::text IS NULL OR v.categories @> ARRAY[$1::text])
    AND ($2::bigint IS NULL OR v.age_limit <= $2)
    AND ($3::text IS NULL OR a.id > $3)
ORDER BY a.id LIMIT $4
