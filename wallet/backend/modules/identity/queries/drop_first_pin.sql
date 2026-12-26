-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
DELETE FROM identity.first_pin WHERE session_id = $1 AND set_at IS NULL
