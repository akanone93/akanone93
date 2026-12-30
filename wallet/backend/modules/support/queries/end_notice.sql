-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.service_notice AS n SET state = 'over'
WHERE n.id = $1 AND n.state = 'published'
RETURNING n.services
