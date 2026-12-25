-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT l.sale_id, l.currency, l.amount_minor FROM reach.late_amount AS l WHERE l.charge_id = $1 LIMIT 1
