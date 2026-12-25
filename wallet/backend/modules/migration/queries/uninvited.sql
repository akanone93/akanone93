-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT m.party_id, (SELECT w.number FROM migration.wave AS w WHERE w.state IN ('open', 'done')
    ORDER BY w.number DESC LIMIT 1)
FROM migration.member AS m
WHERE m.invited_wave IS NULL AND (
        m.slot < (SELECT coalesce(max(w.share_ppm), 0) FROM migration.wave AS w
            WHERE w.state IN ('open', 'done'))
        OR m.cohort IN ('staff', 'friend'))
    AND migration.may_switch(m.party_id)
LIMIT $1
