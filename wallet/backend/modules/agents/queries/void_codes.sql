-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.outlet_code SET voided_at = date_trunc('milliseconds', clock_timestamp())
WHERE outlet_id = $1 AND voided_at IS NULL
