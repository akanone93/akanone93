UPDATE connector.call AS c SET state = 'sending', attempts = c.attempts + 1,
    first_sent_at = coalesce(c.first_sent_at, connector.at(n.now)),
    last_sent_at = connector.at(n.now), instruction_id = n.instruction_id,
    permit_id = n.permit_id, instruction_hash = decode(n.instruction_hash, 'hex'),
    permit_hash = decode(n.permit_hash, 'hex'), exit = n.exit, class = NULL, detail = NULL
FROM jsonb_to_record($2::text::jsonb) AS n (now bigint, instruction_id text, permit_id text,
    instruction_hash text, permit_hash text, exit text)
WHERE c.id = $1 AND c.state = 'waiting'
