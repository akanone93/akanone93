-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT s.no, s.kinds, s.missing FROM identity.recovery_sets($1) AS s ORDER BY s.no
LIMIT 10
