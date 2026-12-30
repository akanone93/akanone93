-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT e.mandate_id FROM payment.ended_mandate e WHERE NOT e.told
ORDER BY e.mandate_id LIMIT $1
