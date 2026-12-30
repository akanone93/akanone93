-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO settlement.agreement (agreement_id, version, profile, schedule, delay_days, minimum,
    reserve_share, reserve_days, reserve_max, pay_to, destination_id, instant, float_ceiling, valid_from)
SELECT $1, $2, d.doc->>'profile', d.doc->>'schedule', (d.doc->>'delayDays')::integer,
    (d.doc->>'minimum')::bigint, (d.doc->>'reserveShare')::integer,
    (d.doc->>'reserveDays')::integer, (d.doc->>'reserveMax')::bigint, d.doc->>'payTo',
    d.doc->>'destinationId', (d.doc->>'instant')::boolean, (d.doc->>'floatCeiling')::bigint,
    to_timestamp(($3::bigint)::double precision / 1000)
FROM (SELECT $4::text::jsonb AS doc) AS d
