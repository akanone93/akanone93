-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT found.id FROM (
    (SELECT m.id, m.created_ms FROM unnest($3::text[], $4::text[]) AS o (party, rule)
    JOIN movement.movement AS m ON m.party = o.party AND m.state = 'awaiting_approval'
    JOIN movement.need AS n ON n.quote_id = m.quote_id AND n.rule = o.rule
        AND cardinality(n.holders) = 0
    JOIN movement.quote AS q ON q.id = m.quote_id AND q.expires_ms > $2
    WHERE m.party <> $1 AND (m.created_ms, m.id) < ($7, $8)
    ORDER BY m.created_ms DESC, m.id DESC LIMIT $9)
    UNION
    (SELECT m.id, m.created_ms FROM unnest($5::uuid[]) AS w (source)
    JOIN movement.movement AS m ON m.source = w.source AND m.state = 'awaiting_approval'
    JOIN movement.need AS n ON n.quote_id = m.quote_id AND $1 = ANY (n.holders)
    JOIN movement.quote AS q ON q.id = m.quote_id AND q.expires_ms > $2
    WHERE m.party <> $1 AND (m.created_ms, m.id) < ($7, $8)
        AND NOT EXISTS (SELECT FROM movement.approval AS a
            WHERE a.movement_id = m.id AND a.party = $1)
    ORDER BY m.created_ms DESC, m.id DESC LIMIT $9)
    UNION
    (SELECT m.id, m.created_ms FROM unnest($6::uuid[]) AS c (movement_id)
    JOIN movement.movement AS m ON m.id = c.movement_id AND m.state = 'awaiting_approval'
    JOIN movement.claim AS k ON k.movement_id = m.id AND k.until_ms > $2
    WHERE m.party <> $1 AND (m.created_ms, m.id) < ($7, $8)
    ORDER BY m.created_ms DESC, m.id DESC LIMIT $9)
) AS found
ORDER BY found.created_ms DESC, found.id DESC
LIMIT $9
