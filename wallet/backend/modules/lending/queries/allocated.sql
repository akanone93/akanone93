-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT a.excess > 0 AND NOT a.excess_returned FROM lending.allocation AS a
WHERE a.movement_id = $1 LIMIT 1
