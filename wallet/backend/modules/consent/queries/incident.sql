-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT consent.incident_json(i), i.description, i.measures, i.state, i.version,
    i.authority_notified_at IS NOT NULL
FROM consent.incident AS i WHERE i.id = $1::text::uuid
LIMIT 1
