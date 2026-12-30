-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT asked_device FROM identity.question WHERE approval_id = $1
LIMIT 1
