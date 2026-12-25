-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.carried, p.old_total, p.new_total, p.rounded, p.remaining
FROM wallet.replacement_proof($1) AS p
LIMIT 1
