-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO cards.recovery AS r (debt_id, seq, asked_minor, taken_minor)
SELECT d.id, coalesce((SELECT max(p.seq) FROM cards.recovery AS p WHERE p.debt_id = d.id), 0) + 1,
    d.remaining_minor, NULL
FROM cards.debt AS d WHERE d.id = $1::text::uuid AND d.state = 'open'
    AND NOT EXISTS (SELECT 1 FROM cards.recovery AS o
        WHERE o.debt_id = d.id AND o.taken_minor IS NULL)
