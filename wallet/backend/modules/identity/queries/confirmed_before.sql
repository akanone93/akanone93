-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT c.recovery_id FROM identity.recovery_confirmation AS c
JOIN identity.recovery AS r ON r.id = c.recovery_id
WHERE c.confirmer = $1 AND r.party_id = $2
LIMIT 1
