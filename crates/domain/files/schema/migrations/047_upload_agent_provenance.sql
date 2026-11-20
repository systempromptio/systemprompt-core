-- document_uploads.uploaded_by_agent: whether the session that sent an
-- upload's bytes was opened by an agent, read from the request's signed
-- credential when the session is created. A revision whose content is a blob
-- an agent uploaded for the same user marks its document as agent content
-- (documents.agent_content), whoever lands it, so a page an agent uploads and
-- a person imports is still served under renderedHtml.agentAuthored.
--
-- The default is true: an upload from before this column has no recorded
-- uploader and is read as an agent's, which can only narrow the policy a
-- rendered page is served under. Every insert states the value.
--
-- No backfill: a migration past the files floor is DDL only, because a fresh
-- install stamps it without running it.

ALTER TABLE document_uploads
    ADD COLUMN IF NOT EXISTS uploaded_by_agent BOOLEAN NOT NULL DEFAULT true;
