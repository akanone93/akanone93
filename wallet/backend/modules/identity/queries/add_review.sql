-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.recovery_review (recovery_id, decider, second, allowed, evidence)
VALUES ($1, $2, $3, $4, $5)
