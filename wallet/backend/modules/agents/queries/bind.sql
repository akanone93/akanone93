-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO agents.outlet_device (device_id, outlet_id, bound_by) VALUES ($1, $2, $3)
ON CONFLICT (device_id) WHERE unbound_at IS NULL DO NOTHING RETURNING agents.moment(bound_at)
