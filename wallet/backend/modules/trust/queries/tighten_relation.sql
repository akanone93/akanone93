-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.trusted_person SET above_minor = $2, also = $3
WHERE relation_id = $1 AND state = 'active'
