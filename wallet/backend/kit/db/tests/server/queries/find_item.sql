-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT label, amount, cause_id FROM sample.items WHERE id = $1 LIMIT 1
