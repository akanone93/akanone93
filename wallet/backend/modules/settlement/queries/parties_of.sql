-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.party_id FROM settlement.counterparty c WHERE c.counterparty = $1
LIMIT 100
