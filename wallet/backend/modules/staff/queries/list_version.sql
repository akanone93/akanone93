-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT coalesce(max(v.number), 0) FROM staff.list_version AS v
LIMIT 1
