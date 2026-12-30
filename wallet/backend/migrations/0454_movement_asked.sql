-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- What waits for a decision is found by its payer or its wallet (MOV-052, TRF-024).
CREATE INDEX movement_asked_party ON movement.movement (party, created_ms DESC, id DESC)
    WHERE state = 'awaiting_approval';
CREATE INDEX movement_asked_source ON movement.movement (source, created_ms DESC, id DESC)
    WHERE state = 'awaiting_approval';
