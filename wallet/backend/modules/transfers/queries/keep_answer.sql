-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE transfer.request_key SET answer = $4
WHERE caller = $1 AND operation = $2 AND key = $3 AND answer IS NULL
