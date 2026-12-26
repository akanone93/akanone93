-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The keys that are neither ended nor outside their days.
SELECT k.credential, k.person, k.public FROM {module}.kit_staff_key AS k
WHERE NOT k.ended
    AND (statement_timestamp() AT TIME ZONE 'UTC')::date BETWEEN k.first_day AND k.last_day
