-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE pricing.rates SET state = $4, requested_by = $2, confirmed_by = $3
WHERE id = $1 AND state = $5
