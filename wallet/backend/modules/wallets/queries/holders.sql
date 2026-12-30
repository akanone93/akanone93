-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT party_id, holder_right, relation_id, state, (extract(epoch FROM accepted_at) * 1000)::bigint,
(extract(epoch FROM ended_at) * 1000)::bigint FROM wallet.holder WHERE wallet_id = $1
ORDER BY (holder_right <> 'owner'), asked_at, party_id LIMIT 100
