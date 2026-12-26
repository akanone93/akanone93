-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.outlet_device SET unbound_at = date_trunc('milliseconds', clock_timestamp())
WHERE device_id = $1 AND unbound_at IS NULL RETURNING outlet_id
