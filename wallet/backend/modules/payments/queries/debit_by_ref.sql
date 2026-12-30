-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT d.id, d.content FROM payment.debit d WHERE d.external_ref = $1 LIMIT 1
