-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.outlet_device SET unbound_at = date_trunc('milliseconds', clock_timestamp())
WHERE device_id = $1 AND outlet_id = $2 AND unbound_at IS NULL
RETURNING agents.moment(bound_at), agents.moment(unbound_at)
