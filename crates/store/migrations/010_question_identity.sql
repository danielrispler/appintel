-- Ticket #161 (migration 010). An open question keeps its identity across runs, (claim type,
-- subject, scope) as decision 0005 section 4 keys it, and gains a kind, a
-- typed answer schema (JSON) and the inputs that order it
-- (business-context.md section 4). Every question an M2 store holds was
-- raised for a flow candidate an engine could not confirm, answered yes or
-- no, with no ordering inputs.

ALTER TABLE open_question ADD COLUMN kind TEXT NOT NULL DEFAULT 'unconfirmed_flow';
ALTER TABLE open_question ADD COLUMN answer TEXT NOT NULL
    DEFAULT '{"type":"yes_no_with_reference"}';
ALTER TABLE open_question ADD COLUMN risk TEXT NOT NULL DEFAULT '[]';
ALTER TABLE open_question ADD COLUMN development_impact INTEGER NOT NULL DEFAULT 0;
ALTER TABLE open_question ADD COLUMN blocked_decisions INTEGER NOT NULL DEFAULT 0;
ALTER TABLE open_question ADD COLUMN dependent_requirements TEXT NOT NULL DEFAULT '[]';

-- The questions an evaluation raises (documentation gaps, proposed claims,
-- unknown leaves, missing declarations, contradictions) depend on its basis,
-- so they are kept with its results, as JSON. Results kept before raised none.
ALTER TABLE evaluation_basis ADD COLUMN questions TEXT NOT NULL DEFAULT '[]';
