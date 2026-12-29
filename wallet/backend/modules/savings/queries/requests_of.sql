-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT savings.request_view(r.id, $2) FROM savings.group_request AS r
WHERE r.group_id = $1 ORDER BY r.created_at DESC, r.id LIMIT 100
