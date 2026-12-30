-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT coalesce(r.quality, '') FROM migration.run AS r WHERE r.id = $1
LIMIT 1
