-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT l.id FROM lending.loan AS l WHERE l.application_id = $1 LIMIT 1
