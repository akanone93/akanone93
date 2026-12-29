-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT COALESCE(jsonb_object_agg(p.movement_id, p.order_reference), '{}')::text
FROM merchants.payment AS p WHERE p.movement_id = ANY (string_to_array($1, ','))
    AND p.order_reference IS NOT NULL
LIMIT 1
