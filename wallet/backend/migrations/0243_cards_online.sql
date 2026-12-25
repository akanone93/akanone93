-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Online approvals and tokens of phone wallets and shops (CRD-060 to CRD-065).

CREATE TABLE cards.online_approval (
    id uuid PRIMARY KEY,
    card_id text NOT NULL REFERENCES cards.card (id),
    connector text NOT NULL,
    approval_ref text NOT NULL CHECK (char_length(approval_ref) BETWEEN 1 AND 64),
    content bytea NOT NULL CHECK (octet_length(content) = 32),
    amount_minor bigint NOT NULL CHECK (amount_minor > 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    merchant_ref text NOT NULL,
    statement text NOT NULL,
    expires_ms bigint NOT NULL,
    answered_ms bigint,
    state text NOT NULL CHECK (state IN ('waiting', 'approved', 'declined', 'not_me', 'expired')),
    -- The method of the processor that took the approval over.
    fallback text CHECK (fallback IN ('device_of_processor', 'sms_code')),
    sent boolean NOT NULL,
    cause_id uuid NOT NULL,
    UNIQUE (connector, approval_ref),
    CHECK (state <> 'approved' OR answered_ms < expires_ms)
);
SELECT kit.keep('cards.online_approval', 'state');
CREATE INDEX online_card ON cards.online_approval (card_id);
CREATE INDEX online_open ON cards.online_approval (id) WHERE state = 'waiting' OR NOT sent;

-- The first final answer stands; what was shown does not change.
CREATE FUNCTION cards.guard_online() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state NOT IN ('waiting', 'declined') OR NEW.sent THEN
            RAISE EXCEPTION 'an approval begins waiting or declined' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.card_id, NEW.connector, NEW.approval_ref, NEW.content, NEW.amount_minor,
        NEW.currency, NEW.merchant_ref, NEW.statement, NEW.expires_ms, NEW.fallback)
        IS DISTINCT FROM (OLD.id, OLD.card_id, OLD.connector, OLD.approval_ref, OLD.content,
        OLD.amount_minor, OLD.currency, OLD.merchant_ref, OLD.statement, OLD.expires_ms,
        OLD.fallback)
        OR (OLD.sent AND NOT NEW.sent)
        OR (OLD.state <> 'waiting'
            AND (NEW.state, NEW.answered_ms) IS DISTINCT FROM (OLD.state, OLD.answered_ms)) THEN
        RAISE EXCEPTION 'an answered approval does not change' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'approved' AND OLD.state = 'waiting' AND (NEW.fallback IS NOT NULL
        OR (SELECT c.state FROM cards.card AS c WHERE c.id = NEW.card_id FOR SHARE)
            <> 'active') THEN
        RAISE EXCEPTION 'this payment cannot be approved' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_online BEFORE INSERT OR UPDATE ON cards.online_approval
    FOR EACH ROW EXECUTE FUNCTION cards.guard_online();
ALTER TABLE cards.online_approval ENABLE ALWAYS TRIGGER guard_online;

CREATE TABLE cards.token (
    connector text NOT NULL,
    token_ref text NOT NULL CHECK (char_length(token_ref) BETWEEN 1 AND 64
        AND token_ref !~ '[0-9]{13}'),
    card_id text NOT NULL REFERENCES cards.card (id),
    wallet_kind text NOT NULL CHECK (char_length(wallet_kind) BETWEEN 1 AND 40),
    device_label_code text CHECK (char_length(device_label_code) BETWEEN 1 AND 40),
    state text NOT NULL CHECK (state IN ('active', 'suspended', 'removed')),
    position bigint NOT NULL CHECK (position >= 0),
    removal_unsent boolean NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (connector, token_ref)
);
SELECT kit.keep('cards.token', 'state');
CREATE INDEX token_card ON cards.token (card_id, token_ref);
CREATE INDEX token_live ON cards.token (connector, token_ref) WHERE state <> 'removed';

-- A token is bound to one card and one device; on a dead card it is only to be removed.
CREATE FUNCTION cards.guard_token() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    card cards.card;
BEGIN
    IF TG_OP = 'UPDATE' THEN
        IF (NEW.connector, NEW.token_ref, NEW.wallet_kind, NEW.device_label_code)
            IS DISTINCT FROM (OLD.connector, OLD.token_ref, OLD.wallet_kind,
            OLD.device_label_code)
            OR (OLD.state = 'removed' AND NEW.state <> 'removed')
            OR (OLD.removal_unsent AND NOT NEW.removal_unsent AND NEW.state <> 'removed')
            OR (NEW.card_id <> OLD.card_id AND NOT EXISTS (SELECT 1 FROM cards.card AS c
                WHERE c.id = NEW.card_id AND c.replaces_id = OLD.card_id)) THEN
            RAISE EXCEPTION 'a token does not change so' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    SELECT c.* INTO card FROM cards.card AS c WHERE c.id = NEW.card_id FOR SHARE;
    IF NEW.state <> 'removed' AND (card.state IN ('cancelled', 'expired', 'replaced')
        OR card.block_reason IN ('lost', 'stolen')) THEN
        NEW.removal_unsent := true;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_token BEFORE INSERT OR UPDATE ON cards.token
    FOR EACH ROW EXECUTE FUNCTION cards.guard_token();
ALTER TABLE cards.token ENABLE ALWAYS TRIGGER guard_token;
