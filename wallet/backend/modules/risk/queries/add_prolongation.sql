-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.prolongation (movement, ends_at, case_id, reason, first_staff, second_staff)
SELECT k.movement, $2, $3, $4, $5, $6 FROM risk.kept AS k WHERE k.restriction = $1
