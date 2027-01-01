-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.id, to_char(r.valid_to AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'), r.kind,
    r.help_currency, r.help_most, coalesce(array_to_string(r.help_payees, ' '), '')
FROM party.relation AS r
JOIN party.party AS f ON f.id = r.from_party AND f.state = 'active'
LEFT JOIN party.party AS t ON t.id = r.to_party
WHERE r.from_party = $1 AND r.to_ref = $2 AND r.state = 'active' AND $3 = ANY (r.rights)
    AND (r.to_party IS NULL OR t.state = 'active')
    -- A representative of an organisation has evidence of its authority (PTY-071).
    AND (t.kind IS DISTINCT FROM 'organisation' OR r.evidence IS NOT NULL)
    AND r.valid_from <= least(clock_timestamp(), $4::text::timestamptz)
    AND (r.valid_to IS NULL
        OR r.valid_to > greatest(clock_timestamp(), $4::text::timestamptz))
ORDER BY r.valid_to DESC NULLS FIRST
LIMIT 1
