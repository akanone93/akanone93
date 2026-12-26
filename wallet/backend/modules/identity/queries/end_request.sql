-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.request SET state = $5, answer = $6
WHERE caller = $1 AND operation = $2 AND key = $3 AND turn = $4 AND state = 'running'
