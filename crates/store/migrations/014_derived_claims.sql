-- Ticket #178. The claims an evaluation derives from the run and its basis
-- (the `personal_data_signal` name signals and `gdpr:erasure_reach`), kept
-- with the results that rest on them, so an export cites the claims the
-- results were computed from instead of deriving them again. Results kept
-- before this migration have NULL here: they are not reused, since the
-- basis need not change with this build (a pack or store change alone does
-- not move the evaluation code hash), and are evaluated again.

ALTER TABLE evaluation_basis ADD COLUMN derived TEXT;
