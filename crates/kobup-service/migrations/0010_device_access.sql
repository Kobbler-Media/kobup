-- What a device signed in with, so removing it can sign it out. Both are NULL until it next checks in.
ALTER TABLE devices ADD COLUMN auth_token_id TEXT REFERENCES auth_tokens(id) ON DELETE SET NULL;
ALTER TABLE devices ADD COLUMN guest_id TEXT REFERENCES guests(id) ON DELETE SET NULL;
