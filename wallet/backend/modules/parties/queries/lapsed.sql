-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.proposed_at + $2::bigint * interval '1 second' <= $3::text::timestamptz
FROM party.relation AS r WHERE r.id = $1
LIMIT 1
