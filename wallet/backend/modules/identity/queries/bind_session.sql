-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.session SET party_id = $2, device_id = $3
WHERE id = $1 AND state = 'starting' AND party_id IS NULL
