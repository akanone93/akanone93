-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT movement_id, original_id, staff FROM movement.reversal WHERE movement_id = ANY ($1)
LIMIT cardinality($1)
