-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT d.party_id FROM support.dispute AS d WHERE d.id = $1
LIMIT 1
