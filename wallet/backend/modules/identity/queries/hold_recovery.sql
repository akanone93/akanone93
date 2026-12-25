-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.recovery SET needs_review = true
WHERE id = $1 AND state IN ('proving', 'waiting')
