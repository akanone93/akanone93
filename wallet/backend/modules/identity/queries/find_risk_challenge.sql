-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT way FROM identity.risk_challenge WHERE session_id = $1
LIMIT 1
