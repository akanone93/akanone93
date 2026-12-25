-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(t)::text, c.processor_ref, c.state, c.block_reason, s.id, s.processor_ref
FROM cards.token AS t JOIN cards.card AS c ON c.id = t.card_id
    LEFT JOIN cards.card AS s ON s.replaces_id = c.id AND s.state <> 'cancelled'
        AND s.processor_ref IS NOT NULL
WHERE t.state <> 'removed' AND (t.removal_unsent OR c.state IN ('cancelled', 'expired', 'replaced')
    OR c.block_reason IN ('lost', 'stolen'))
ORDER BY t.connector, t.token_ref LIMIT 200
