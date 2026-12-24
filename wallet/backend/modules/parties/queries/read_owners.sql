-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT f.person, f.share, f.path, f.control, f.checked_at
FROM party.beneficial_owners($1, $2) AS f
LIMIT 200
