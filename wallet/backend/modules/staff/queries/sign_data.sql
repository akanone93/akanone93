-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.signed_content, c.class FROM staff.change AS c WHERE c.id = $1
LIMIT 1
