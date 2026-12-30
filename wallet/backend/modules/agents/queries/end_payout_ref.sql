-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.agent SET payout_account_ref = NULL, etag = etag + 1 WHERE row_id = $1
