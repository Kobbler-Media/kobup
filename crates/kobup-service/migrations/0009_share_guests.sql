-- NULL follows the channel's latest release; otherwise the link is for that one release.
ALTER TABLE share_links ADD COLUMN release_id TEXT REFERENCES releases(id) ON DELETE CASCADE;
CREATE INDEX IF NOT EXISTS idx_share_links_release ON share_links(release_id);

-- A Kobup install that was set up from a share link instead of an account.
CREATE TABLE IF NOT EXISTS guests (
    id TEXT PRIMARY KEY NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS guest_links (
    guest_id TEXT NOT NULL REFERENCES guests(id) ON DELETE CASCADE,
    share_link_id TEXT NOT NULL REFERENCES share_links(id) ON DELETE CASCADE,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (guest_id, share_link_id)
);
CREATE INDEX IF NOT EXISTS idx_guest_links_share ON guest_links(share_link_id);
