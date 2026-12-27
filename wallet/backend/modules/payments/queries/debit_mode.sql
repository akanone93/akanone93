-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.mode FROM payment.debit_choice c WHERE c.party_id = $1 LIMIT 1
