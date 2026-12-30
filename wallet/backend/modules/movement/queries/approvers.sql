-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT a.party FROM movement.approval AS a
WHERE a.movement_id = $1 AND a.decision = 'approve' ORDER BY a.party
LIMIT 100
