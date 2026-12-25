-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.id FROM migration.run AS r WHERE r.state = 'accepted' ORDER BY r.id
LIMIT 100000
