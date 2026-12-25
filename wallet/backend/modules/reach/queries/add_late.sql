-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO reach.late_amount (charge_id, sale_id, currency, amount_minor)
VALUES ($1, $2, $3, $4) ON CONFLICT (charge_id) DO NOTHING
