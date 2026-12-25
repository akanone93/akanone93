-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.rights, o.version FROM staff.role AS o WHERE o.code = $1
LIMIT 1
