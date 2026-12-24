-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.id FROM config.release r
WHERE r.state = 'active'
    AND NOT EXISTS (SELECT FROM config.activation_change c
        WHERE c.release_id = r.id AND c.change_id IS NOT NULL)
    AND NOT EXISTS (SELECT FROM config.activation_signature s WHERE s.release_id = r.id)
ORDER BY r.id
LIMIT 100
