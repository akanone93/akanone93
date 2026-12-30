-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.recovery SET state = 'completed', device_id = $2
WHERE id = $1 AND state = 'ready'
