-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- One runner at a time for each database.
SELECT pg_advisory_xact_lock(7311086742590415), to_regclass('kit.migrations') IS NOT NULL
