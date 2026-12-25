-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id FROM support.conversation AS c
WHERE c.team = ANY ($1) AND ($2::text IS NULL OR c.state = $2) AND c.id < $3
ORDER BY c.id DESC LIMIT 31
