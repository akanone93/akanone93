-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_build_object('partyId', s.party_id, 'outletId', s.outlet_id,
    'rights', (SELECT coalesce(jsonb_agg('AGENT_RIGHT_' || upper(r)), '[]') FROM unnest(s.rights) AS r),
    'limitPerService', jsonb_build_object('currencyCode', s.currency,
        'minorUnits', s.limit_per_service::text),
    'limitPerDay', jsonb_build_object('currencyCode', s.currency,
        'minorUnits', s.limit_per_day::text),
    'workingHours', s.working_hours, 'active', s.active)::text
FROM agents.assistant AS s WHERE s.outlet_id = $1 AND s.party_id = $2
LIMIT 1
