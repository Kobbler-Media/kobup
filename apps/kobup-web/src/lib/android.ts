const VERSIONS: Record<number, string> = {
  24: '7.0',
  25: '7.1',
  26: '8.0',
  27: '8.1',
  28: '9',
  29: '10',
  30: '11',
  31: '12',
  32: '12L',
  33: '13',
  34: '14',
  35: '15',
  36: '16',
  37: '17'
};

export function androidVersion(sdk: number): string {
  return VERSIONS[sdk] ? `Android ${VERSIONS[sdk]}+` : `Android API ${sdk}+`;
}

const ABI_LABELS: Record<string, string> = {
  'arm64-v8a': 'most phones and tablets',
  'armeabi-v7a': 'older phones and TV sticks',
  x86_64: 'Intel and AMD devices',
  x86: 'older Intel devices'
};

export function abiLabel(abis: string[]): string {
  return abis.map((abi) => ABI_LABELS[abi] ?? abi).join(', ');
}

export const isAndroid = () => /Android/i.test(navigator.userAgent);

/** Opens a share link in the Kobup app, or the page to get Kobup when it isn't installed. */
export function openInKobupUrl(token: string, serverUrl: string): string {
  const fallback = encodeURIComponent(`${location.origin}/get`);
  return (
    `intent://share/${token}?server=${encodeURIComponent(serverUrl)}` +
    `#Intent;scheme=kobup;package=com.kobup.app;S.browser_fallback_url=${fallback};end`
  );
}
