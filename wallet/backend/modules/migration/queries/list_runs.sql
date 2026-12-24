-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT r.id FROM migration.run AS r WHERE $1::uuid IS NULL OR r.id < $1 ORDER BY r.id DESC LIMIT $2
