-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT movement_id = $2 AND amount = $3 FROM pricing.returns WHERE return_id = $1
LIMIT 1
