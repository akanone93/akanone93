-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.party_id FROM support.complaint AS c WHERE c.id = $1 LIMIT 1
