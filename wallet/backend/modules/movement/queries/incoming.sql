-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT i.decision, i.why FROM movement.incoming AS i WHERE i.movement_id = $1 LIMIT 1
