-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE insight.budget SET state = 'ended', etag = etag + 1
WHERE party_id = $1 AND state <> 'ended' AND period = 'custom' AND to_date < $2::text::date
