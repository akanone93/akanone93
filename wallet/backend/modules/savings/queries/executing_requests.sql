-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.id::text FROM savings.group_request AS r
WHERE r.state = 'executing' ORDER BY r.id LIMIT 500
