-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT true FROM lending.cancellation AS c WHERE c.movement_id = $1 LIMIT 1
