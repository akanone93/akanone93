-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT consent.run_json(r) FROM consent.run AS r
WHERE ($1::text IS NULL OR r.id = $1::uuid) AND ($2::text IS NULL OR r.id > $2::uuid)
ORDER BY r.id LIMIT $3
