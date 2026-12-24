-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id FROM cards.card AS c WHERE c.connector = $1 AND c.processor_ref = $2
LIMIT 1
