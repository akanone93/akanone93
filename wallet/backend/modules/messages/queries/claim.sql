WITH done AS MATERIALIZED (SELECT c.message_id, c.channel, c.number, c.try, c.claim, c.was_called,
    c.party_id, c.template_key, c.topic, c.closure, c.language, c.release, c.sealed, c.resend,
    c.previous
    FROM message.claim($1) AS c)
SELECT d.message_id, d.channel, d.number, d.try, d.claim, d.was_called, d.party_id,
    d.template_key, d.topic, d.closure, d.language, d.release, d.sealed, d.resend, d.previous
FROM done AS d
