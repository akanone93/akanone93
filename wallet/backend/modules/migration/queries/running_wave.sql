-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT w.number, w.state, migration.figure_fault(w.number) FROM migration.wave AS w
WHERE w.state <> 'planned' ORDER BY w.number DESC LIMIT 1
