-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE accounts.older SET tried_at = transaction_timestamp() WHERE link = ANY($1)
