-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE config.institution SET state = $2, changed_by = $3, second_by = $4, reason = $5,
    closing_date = coalesce($6::text::date, closing_date), etag = etag + 1
WHERE etag = $1 AND one
RETURNING etag
