-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.device SET platform_device_id = $2
WHERE id = $1 AND identity.has_room($1, $2, $3)
RETURNING true
