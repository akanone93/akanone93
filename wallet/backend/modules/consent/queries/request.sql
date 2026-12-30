-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT consent.request_json(r), r.party_id, r.type, r.state, r.version, r.details, r.reason,
    coalesce(r.file_expires_at <= clock_timestamp(), false), r.deadline_at
FROM consent.request AS r WHERE r.id = $1::text::uuid
LIMIT 1
