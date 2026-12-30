-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.version FROM settlement.agreement a WHERE a.agreement_id = $1
ORDER BY a.version DESC LIMIT 1
