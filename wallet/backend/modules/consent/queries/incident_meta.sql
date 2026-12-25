-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT i.class, i.categories, i.filter FROM consent.incident AS i WHERE i.id = $1::text::uuid
LIMIT 1
