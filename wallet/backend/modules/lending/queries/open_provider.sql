-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT p.movement_id FROM lending.provider_repayment AS p
WHERE NOT p.reported ORDER BY p.movement_id LIMIT $1
