-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.request SET state = 'done', answer = $5
WHERE caller = $1 AND operation = $2 AND key = $3 AND content = $4 AND state = 'running'
