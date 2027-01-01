-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.party_id FROM transfer.schedule AS s WHERE s.id = $1
LIMIT 1
