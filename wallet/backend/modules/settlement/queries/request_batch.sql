-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.content, r.answer FROM settlement.request r
WHERE r.caller = $1 AND r.operation = 'PayOutNowBatch' AND r.key = $2
LIMIT 1
