/** Takes `owner/name` or any URL into the repository. */
export function parseRepo(input: string): { owner: string; repo: string } | null {
  const path = input.trim().replace(/^(https?:\/\/)?(www\.)?github\.com\//, '');
  const match = /^([\w.-]+)\/([\w.-]+)(\/.*)?$/.exec(path);
  return match ? { owner: match[1], repo: match[2].replace(/\.git$/, '') } : null;
}
