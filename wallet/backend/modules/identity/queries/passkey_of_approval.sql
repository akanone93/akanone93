-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT id, party_id FROM identity.passkey WHERE approval_id = $1
LIMIT 1
