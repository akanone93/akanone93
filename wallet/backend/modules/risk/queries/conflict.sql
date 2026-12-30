-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT coalesce(bool_or(l.own_party = ANY($2)), false),
    coalesce(bool_or(l.own_party = ANY($2) OR l.related && $2), false)
FROM risk.staff_link AS l WHERE l.staff = ANY($1)
LIMIT 1
