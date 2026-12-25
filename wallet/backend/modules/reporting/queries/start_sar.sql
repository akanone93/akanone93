-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE report.sar SET state = 'sending', send_ref = $3,
    sending_since = timestamptz 'epoch' + $2::bigint * interval '1 millisecond'
WHERE id = $1 AND state = 'approved'
