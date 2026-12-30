-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE staff.session AS s SET ended_at = transaction_timestamp()
WHERE s.id = ANY($1) AND s.ended_at IS NULL RETURNING s.id
