WITH done AS MATERIALIZED (SELECT activated, ended FROM movement.activate_mandate($1))
SELECT d.activated, d.ended FROM done AS d
