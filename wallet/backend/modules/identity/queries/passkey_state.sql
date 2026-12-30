-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT state FROM identity.passkey WHERE id = $1 AND party_id = $2
LIMIT 1
