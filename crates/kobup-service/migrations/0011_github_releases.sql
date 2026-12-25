-- What a linked repository has to offer. APKs are only downloaded for the versions devices ask for;
-- version_code is known once one has been.
CREATE TABLE IF NOT EXISTS github_releases (
    id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    tag TEXT NOT NULL,
    notes TEXT,
    prerelease INTEGER NOT NULL DEFAULT 0,
    published_at TEXT NOT NULL,
    assets_json TEXT NOT NULL,
    version_code INTEGER,
    UNIQUE(project_id, tag)
);
