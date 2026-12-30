-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT x.id, x.name, x.redirect_addresses, x.groups, x.public_key, x.version
FROM staff.client AS x WHERE x.id > $1 ORDER BY x.id LIMIT $2
