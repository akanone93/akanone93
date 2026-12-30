UPDATE connector.call AS c SET cause_id = c.cause_id WHERE c.id = $1
RETURNING (to_jsonb(c) - 'statement' || jsonb_build_object(
    'content_hash', encode(c.content_hash, 'hex'),
    'instruction_hash', encode(c.instruction_hash, 'hex'),
    'permit_hash', encode(c.permit_hash, 'hex'),
    'send_before', connector.ms(c.send_before), 'expected_by', connector.ms(c.expected_by),
    'first_sent_at', connector.ms(c.first_sent_at),
    'last_sent_at', connector.ms(c.last_sent_at),
    'next_attempt_at', connector.ms(c.next_attempt_at),
    'created_at', connector.ms(c.created_at)))::text
