-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.id FROM staff.person AS p WHERE p.id = ANY($1) AND p.state = 'active'
LIMIT 2
