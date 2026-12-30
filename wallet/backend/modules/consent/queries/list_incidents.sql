-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT consent.incident_json(i), i.description, i.measures, i.state, i.version,
    i.authority_notified_at IS NOT NULL
FROM consent.incident AS i
WHERE ($1::text IS NULL OR i.state = $1) AND ($2::text IS NULL OR i.id > $2::uuid)
ORDER BY i.id LIMIT $3
