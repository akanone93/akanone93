-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(*) FROM pg_advisory_xact_lock(7311, hashtext($1)) LIMIT 1
