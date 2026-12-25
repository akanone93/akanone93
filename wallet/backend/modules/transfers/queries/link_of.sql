-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT l.movement_id = $2 FROM transfer.movement_link l WHERE l.quote_id = $1
LIMIT 1
