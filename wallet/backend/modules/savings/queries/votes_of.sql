-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT savings.vote_view(v.id) FROM savings.vote AS v
WHERE v.group_id = $1 ORDER BY v.id LIMIT 100
