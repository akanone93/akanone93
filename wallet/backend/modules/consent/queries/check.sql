-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.id FROM consent.record AS r
WHERE r.party_id = $1 AND r.purpose = $2 AND r.receiver = $3 AND r.state = 'given'
    AND (r.expires_at IS NULL OR r.expires_at > clock_timestamp()) AND r.scope @> $4
    AND NOT EXISTS (SELECT FROM consent.restriction AS s
        WHERE s.party_id = r.party_id AND s.purpose = r.purpose)
    -- CNS-031: a passed version that must be accepted and was never accepted.
    AND (r.purpose <> 'terms' OR NOT EXISTS (SELECT FROM consent.terms AS t
        WHERE t.purpose = 'terms' AND t.accept_by < clock_timestamp()
            AND NOT EXISTS (SELECT FROM consent.record AS a WHERE a.party_id = r.party_id
                AND a.purpose = t.purpose AND a.text_id = t.text_id
                AND a.text_version = t.text_version)))
    AND (r.purpose <> 'marketing' OR cardinality($4) = 1)
LIMIT 1
