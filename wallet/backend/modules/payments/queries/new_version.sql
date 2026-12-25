-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO payment.catalogue (version, billers)
SELECT coalesce((SELECT max(c.version) FROM payment.catalogue c), 0) + 1, $1
RETURNING version
