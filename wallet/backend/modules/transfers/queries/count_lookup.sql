-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT l.allowed, l.counted FROM transfer.count_lookup($1, $2, $3, $4) AS l
