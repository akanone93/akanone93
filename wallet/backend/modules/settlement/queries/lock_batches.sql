-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH held AS MATERIALIZED (SELECT b.id, b.state, b.payout, b.differs, b.money_step, b.prepared_by
    FROM settlement.lock_batches($1) AS b)
SELECT h.id, h.state, h.payout, h.differs, h.money_step, h.prepared_by FROM held AS h
