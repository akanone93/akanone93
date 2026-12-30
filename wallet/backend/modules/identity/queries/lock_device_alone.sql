-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT party_id, state FROM identity.device WHERE id = ANY($1) ORDER BY id FOR NO KEY UPDATE
