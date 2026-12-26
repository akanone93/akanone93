-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT entries, set_at FROM identity.first_pin WHERE session_id = $1
LIMIT 1
