-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT confirmer, second FROM identity.recovery_confirmation WHERE recovery_id = $1
LIMIT 5
