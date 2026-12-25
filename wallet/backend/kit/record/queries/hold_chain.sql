-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE {module}.kit_chains SET sent = sent WHERE chain = $1
RETURNING seq, hash, floor(extract(epoch FROM clock_timestamp()) * 1000)::bigint
