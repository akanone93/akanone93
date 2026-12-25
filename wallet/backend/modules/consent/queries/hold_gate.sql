-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The same lock that the placing of a hold takes alone (`consent.guard_hold`).
SELECT true FROM (SELECT pg_advisory_xact_lock_shared(7390, 0)) AS gate
LIMIT 1
