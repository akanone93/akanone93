-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT coalesce(max(snapshot_number), 0) FROM config.release WHERE snapshot_number IS NOT NULL
LIMIT 1
