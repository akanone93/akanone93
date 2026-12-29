-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.first_pin SET set_at = $2 WHERE session_id = $1 AND set_at IS NULL
RETURNING session_id
