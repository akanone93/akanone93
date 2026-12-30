-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.recovery SET completing_at = NULL, sealed_set = NULL
WHERE id = $1 AND state = 'ready'
