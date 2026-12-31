-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.id FROM consent.record AS r
WHERE r.party_id = $1 AND r.purpose = $2 AND r.receiver = $3 AND r.state = 'given'
    AND (r.expires_at IS NULL OR r.expires_at > clock_timestamp()) AND r.scope @> $4
    AND NOT EXISTS (SELECT FROM consent.restriction AS s
        WHERE s.party_id = r.party_id AND s.purpose = r.purpose)
    -- CNS-031: a passed version that must be accepted and was never accepted. Only the version in
    -- force can be accepted (CNS-003), so that a later one stands for all before it.
    AND (r.purpose <> 'terms' OR NOT EXISTS (SELECT FROM consent.terms AS t
        WHERE t.purpose = 'terms' AND t.accept_by < clock_timestamp()
            AND NOT EXISTS (SELECT FROM consent.record AS a JOIN consent.terms AS l
                ON l.purpose = a.purpose AND l.text_id = a.text_id
                    AND l.text_version = a.text_version
                WHERE a.party_id = r.party_id AND a.purpose = t.purpose
                    AND l.effective_from >= t.effective_from)))
    AND (r.purpose <> 'marketing' OR cardinality($4) = 1)
LIMIT 1
