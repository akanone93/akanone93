-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT guardian_id FROM identity.guardian WHERE party_id = $1
LIMIT 1
