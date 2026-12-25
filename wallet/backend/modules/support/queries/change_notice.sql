-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.service_notice AS n SET services = $2, channels = $3,
    from_at = $4, expected_until = $5, alerted_at = NULL
WHERE n.id = $1 AND n.state = 'published'
