-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT staff.holds(p.id, $2, p.unit, p.place, NULL, NULL), p.unit
FROM staff.person AS p WHERE p.id = $1
LIMIT 1
