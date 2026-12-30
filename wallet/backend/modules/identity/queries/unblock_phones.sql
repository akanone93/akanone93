-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.device SET state = 'trusted' WHERE id = ANY($2) AND party_id = $1 AND state = 'blocked'
