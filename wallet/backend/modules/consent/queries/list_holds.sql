-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT consent.hold_json(h), h.reason, h.state FROM consent.hold AS h
WHERE ($1::text IS NULL OR h.subject_ref = $1) AND ($2::text IS NULL OR h.state = $2)
    AND ($3::text IS NULL OR h.id > $3::uuid)
ORDER BY h.id LIMIT $4
