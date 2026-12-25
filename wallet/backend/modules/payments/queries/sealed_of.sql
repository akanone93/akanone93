-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT t.sealed FROM payment.token t WHERE t.purchase_id = $1 LIMIT 1
