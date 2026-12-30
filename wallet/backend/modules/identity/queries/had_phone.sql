-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT EXISTS (SELECT FROM identity.device WHERE party_id = $1 AND trusted_at IS NOT NULL)
LIMIT 1
