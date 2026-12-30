-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.callback AS c SET queued_at = transaction_timestamp()
WHERE c.id = ANY ($1)
