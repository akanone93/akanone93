-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE risk.kept SET free_due = true WHERE restriction = $1 AND NOT free_due AND state <> 'free'
