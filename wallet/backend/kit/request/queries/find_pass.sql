-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The key of the intention under which a pass was noted.
SELECT key FROM {module}.kit_passes WHERE session = $1 AND nonce = $2 AND op = $3 LIMIT 1
