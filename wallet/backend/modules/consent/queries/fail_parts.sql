-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE consent.part SET state = 'failed' WHERE request_id = $1::text::uuid AND state = 'asked'
