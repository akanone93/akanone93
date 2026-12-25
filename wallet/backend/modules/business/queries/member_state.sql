-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT m.state FROM business.member m WHERE m.account_id = $1 AND m.party_id = $2
LIMIT 1
