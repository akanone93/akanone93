-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT d.id FROM payment.debit d WHERE d.id = $1 AND d.party_id = $2 LIMIT 1
