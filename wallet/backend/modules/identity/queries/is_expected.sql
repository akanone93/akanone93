-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT EXISTS (SELECT FROM identity.expected WHERE party_id = $1)
    OR EXISTS (SELECT FROM identity.guardian WHERE party_id = $1)
LIMIT 1
