-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT EXISTS (SELECT 1 FROM trust.kept_amount AS k
    WHERE k.receiver_id = $1 AND k.state IN ('asked', 'kept'))
LIMIT 1
