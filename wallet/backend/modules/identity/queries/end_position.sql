-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT pg_snapshot_xmin(pg_current_snapshot())::text
LIMIT 1
