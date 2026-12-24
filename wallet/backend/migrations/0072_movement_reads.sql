-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- A list of movements is read for one party, as payer or as receiver, the newest first.
CREATE INDEX movement_by_party ON movement.movement (party, created_ms DESC, id DESC);
CREATE INDEX movement_by_receiver ON movement.movement (destination_party, created_ms DESC, id DESC)
    WHERE state = 'completed';
