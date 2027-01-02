-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.receiver_claim SET queued = $2 WHERE movement_id = $1 AND queued < $2
