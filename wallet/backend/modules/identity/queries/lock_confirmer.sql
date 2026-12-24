-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- After the recovery.
SELECT state, outlet_id FROM identity.confirmer WHERE party_id = ANY($1)
ORDER BY party_id FOR NO KEY UPDATE
