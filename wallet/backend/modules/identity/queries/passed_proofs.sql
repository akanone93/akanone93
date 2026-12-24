-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT kind, at FROM identity.session_proof
WHERE session_id = $1 AND passed ORDER BY at LIMIT 20
