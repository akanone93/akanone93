-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- For the changes that two requests may not make at once.
SELECT state FROM identity.access WHERE party_id = ANY($1) ORDER BY party_id FOR NO KEY UPDATE
