-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The confirmations of the holders of a joint wallet for one change (WAL-042), and a change
-- after which there is no other holder.

-- One row for each holder: what this person has confirmed last.
CREATE TABLE wallet.holder_vote (
    wallet_id uuid NOT NULL,
    party_id text NOT NULL,
    -- The state of the wallet that the person has seen. A change of the wallet voids the vote.
    etag bigint NOT NULL,
    content bytea NOT NULL CHECK (octet_length(content) = 32),
    voted_at timestamptz NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (wallet_id, party_id),
    FOREIGN KEY (wallet_id, party_id) REFERENCES wallet.holder (wallet_id, party_id)
);
SELECT kit.keep('wallet.holder_vote', 'state');

-- Keeps the vote of one holder and says whether every active holder has confirmed the same
-- change of the same state in time. The caller holds the lock of the wallet.
CREATE FUNCTION wallet.holders_agree(p_wallet uuid, p_party text, p_etag bigint, p_content bytea,
    p_age bigint) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO wallet.holder_vote AS v (wallet_id, party_id, etag, content, voted_at)
        VALUES (p_wallet, p_party, p_etag, p_content, clock_timestamp())
    ON CONFLICT (wallet_id, party_id) DO UPDATE
        SET etag = excluded.etag, content = excluded.content, voted_at = excluded.voted_at;
    RETURN NOT EXISTS (SELECT FROM wallet.holder AS h WHERE h.wallet_id = p_wallet
        AND h.state = 'active' AND h.holder_right IN ('owner', 'joint_holder')
        AND NOT EXISTS (SELECT FROM wallet.holder_vote AS v WHERE v.wallet_id = p_wallet
            AND v.party_id = h.party_id AND v.etag = p_etag AND v.content = p_content
            AND v.voted_at > clock_timestamp() - make_interval(secs => p_age)));
END;
$$;

-- The answer changes: `waiting` keeps the vote until the others have confirmed the same.
DROP FUNCTION wallet.set_holders(uuid, text, bigint, text[], text[], text, text[]);
CREATE FUNCTION wallet.set_holders(p_wallet uuid, p_party text, p_etag bigint, p_parties text[],
    p_relations text[], p_signing text, p_nobody boolean, p_age bigint)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    w wallet.wallet%ROWTYPE;
    listed boolean := cardinality(p_parties) > 0;
    content text;
BEGIN
    SELECT x.* INTO w FROM wallet.wallet AS x WHERE x.id = p_wallet AND x.state = 'active'
        AND EXISTS (SELECT FROM wallet.holder AS h WHERE h.wallet_id = x.id
            AND h.party_id = p_party AND h.state = 'active'
            AND h.holder_right IN ('owner', 'joint_holder')) FOR UPDATE;
    IF NOT FOUND THEN
        RETURN 'not_found';
    END IF;
    IF w.etag <> p_etag THEN
        RETURN 'changed';
    END IF;
    IF w.purpose <> 'joint' OR (p_nobody AND listed) OR p_signing = 'single' OR w.owner_ref = ANY (p_parties)
        OR cardinality(p_parties) <> (SELECT count(DISTINCT u) FROM unnest(p_parties) AS u)
    THEN
        RETURN 'holders';
    END IF;
    IF p_nobody OR (w.signing = 'all' AND p_signing <> 'all')
        OR (listed AND (EXISTS (SELECT FROM unnest(p_parties) AS u(party)
                WHERE NOT EXISTS (SELECT FROM wallet.holder AS h WHERE h.wallet_id = p_wallet
                    AND h.party_id = u.party AND h.state IN ('active', 'asked')))
            OR EXISTS (SELECT FROM wallet.holder AS h WHERE h.wallet_id = p_wallet
                AND h.state = 'active' AND h.holder_right = 'joint_holder'
                AND h.party_id <> p_party AND h.party_id <> ALL (p_parties))))
    THEN
        SELECT concat_ws(' ', p_signing, p_nobody,
                string_agg(u.party || ':' || coalesce(u.relation, ''), ' ' ORDER BY u.party))
            INTO content FROM unnest(p_parties, p_relations) AS u(party, relation);
        IF NOT wallet.holders_agree(p_wallet, p_party, p_etag,
            sha256(convert_to(content, 'UTF8')), p_age)
        THEN
            RETURN 'waiting';
        END IF;
    END IF;
    IF listed OR p_nobody THEN
        UPDATE wallet.holder AS h SET state = 'ended', ended_at = clock_timestamp()
            WHERE h.wallet_id = p_wallet AND h.holder_right = 'joint_holder'
                AND h.state IN ('active', 'asked') AND h.party_id <> ALL (p_parties);
        INSERT INTO wallet.holder AS h (wallet_id, party_id, holder_right, relation_id, state)
            SELECT p_wallet, u.party, 'joint_holder', u.relation, 'asked'
            FROM unnest(p_parties, p_relations) AS u(party, relation)
        ON CONFLICT (wallet_id, party_id) DO UPDATE SET state = 'asked',
            relation_id = excluded.relation_id, asked_at = clock_timestamp(),
            accepted_at = NULL, ended_at = NULL
        WHERE h.state IN ('ended', 'declined');
    END IF;
    UPDATE wallet.wallet SET signing = p_signing, etag = etag + 1 WHERE id = p_wallet;
    RETURN 'done';
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON wallet.holder_vote FROM wallet_write;
REVOKE EXECUTE ON FUNCTION wallet.holders_agree(uuid, text, bigint, bytea, bigint),
    wallet.set_holders(uuid, text, bigint, text[], text[], text, boolean, bigint) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION
    wallet.set_holders(uuid, text, bigint, text[], text[], text, boolean, bigint)
    TO wallet_write;
