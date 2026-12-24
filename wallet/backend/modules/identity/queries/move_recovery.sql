-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.recovery SET state = $2, end_reason = $3
WHERE id = $1 AND state IN ('proving', 'waiting', 'review', 'ready') AND state <> $2
