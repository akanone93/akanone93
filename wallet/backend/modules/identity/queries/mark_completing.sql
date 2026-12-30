-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.recovery SET completing_at = transaction_timestamp(), sealed_set = $2
WHERE id = $1 AND state = 'ready' AND completing_at IS NULL
