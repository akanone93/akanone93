-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Gives the event the next number of its subject and tells each subscriber that wants it.
WITH counted AS (
    INSERT INTO {module}.kit_subjects AS s (subject, sequence) VALUES ($1, 1)
    ON CONFLICT (subject) DO UPDATE SET sequence = s.sequence + 1
    RETURNING s.sequence
), written AS (
    INSERT INTO {module}.kit_outbox AS o (kind, subject, sequence, trace, data)
    SELECT $2, $1, c.sequence, $3, $4 FROM counted AS c
    RETURNING o.id, o.sequence
), told AS (
    INSERT INTO {module}.kit_deliveries AS d (subscriber, subject, wanted)
    SELECT w.subscriber, $1, e.sequence
    FROM unnest($5::text[]) AS w (subscriber) CROSS JOIN written AS e
    ORDER BY w.subscriber
    ON CONFLICT (subscriber, subject) DO UPDATE SET wanted = excluded.wanted,
        due_at = CASE WHEN d.passed = d.wanted THEN '-infinity' ELSE d.due_at END
)
SELECT e.id, e.sequence FROM written AS e
