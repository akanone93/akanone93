-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT m.window_code, m.state FROM reach.membership AS m WHERE m.party_id = $1 LIMIT 1
