export function formatSize(bytes: number): string {
  if (bytes >= 1_000_000_000) return `${(bytes / 1_000_000_000).toFixed(1)} GB`;
  if (bytes >= 1_000_000) return `${(bytes / 1_000_000).toFixed(1)} MB`;
  if (bytes >= 1_000) return `${(bytes / 1_000).toFixed(0)} KB`;
  return `${bytes} B`;
}

/** The API sends UTC timestamps without a zone. */
export function formatDate(timestamp: string): string {
  return new Date(`${timestamp.replace(' ', 'T')}Z`).toLocaleDateString();
}
