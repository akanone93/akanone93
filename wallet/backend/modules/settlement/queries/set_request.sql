-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO settlement.request (caller, operation, key, content, answer)
VALUES ($1, 'PayOutNowBatch', $2, $3, $4)
