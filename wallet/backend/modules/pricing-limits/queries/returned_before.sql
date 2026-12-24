-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT coalesce(sum(amount), 0)::bigint FROM pricing.returns WHERE movement_id = $1
LIMIT 1
