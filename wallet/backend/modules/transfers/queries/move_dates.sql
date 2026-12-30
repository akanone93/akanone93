-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT coalesce(string_agg(transfer.moved(d, $2, string_to_array($3, ',')::date[])::text,
    ',' ORDER BY d), '')
FROM unnest(string_to_array($1, ',')::date[]) AS d
LIMIT 1
