-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(*) FROM pg_advisory_xact_lock(hashtextextended('config activation', 0)) LIMIT 1
