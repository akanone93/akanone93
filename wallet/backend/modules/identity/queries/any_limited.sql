-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT true FROM identity.device WHERE id = ANY($1) AND state = 'limited'
LIMIT 1
