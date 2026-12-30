-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(*) FROM staff.known_right AS k WHERE k.name = ANY ($1)
LIMIT 1
