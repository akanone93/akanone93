-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.release_id, c.change_id FROM config.activation_change c
WHERE c.change_id IS NOT NULL
    AND NOT EXISTS (SELECT FROM config.activation_signature s WHERE s.release_id = c.release_id)
ORDER BY c.release_id
LIMIT 100
