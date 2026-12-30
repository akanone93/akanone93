-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT m.id FROM movement.movement AS m WHERE m.id = $1 AND movement.agreed(m.id)
LIMIT 1
