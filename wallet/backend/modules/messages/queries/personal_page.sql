-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT m.id, m.subject, m.template_key, m.release, m.topic, m.category, m.language, m.sealed,
    m.state, m.created_at, m.expires_at, m.read_at,
    ARRAY(SELECT d.reference FROM message.document AS d WHERE d.message_id = m.id
        ORDER BY d.number)
FROM message.message AS m
WHERE m.party_id = $1 AND m.removed_at IS NULL AND m.id > $2
ORDER BY m.id LIMIT $3
