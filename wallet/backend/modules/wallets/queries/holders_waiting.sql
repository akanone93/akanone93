-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- The active holders whose confirmation the last change of $2 still waits for.
SELECT h.party_id
FROM wallet.holder AS h
JOIN wallet.holder_vote AS mine ON mine.wallet_id = h.wallet_id AND mine.party_id = $2
WHERE h.wallet_id = $1 AND h.state = 'active' AND h.holder_right IN ('owner', 'joint_holder')
    AND NOT EXISTS (
        SELECT 1 FROM wallet.holder_vote AS v
        WHERE v.wallet_id = h.wallet_id AND v.party_id = h.party_id AND v.etag = mine.etag
            AND v.content = mine.content
            AND v.voted_at > clock_timestamp() - make_interval(secs => $3::bigint)
    )
ORDER BY h.party_id
LIMIT 100
