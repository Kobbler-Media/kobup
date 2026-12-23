import {
  finishPasskeyLogin,
  finishPasskeyRegistration,
  startPasskeyLogin,
  startPasskeyRegistration
} from '#lib/api/client.js';
import type { LoginResponse, PasskeyJson } from '#lib/types.js';

const USED_KEY = 'kobup-passkey';

/** Whether this browser has signed in with, or added, a passkey before. */
export function passkeyUsedHere(): boolean {
  return localStorage.getItem(USED_KEY) !== null;
}

/** False outside HTTPS and localhost too, where browsers hide the API. */
export function passkeysSupported(): boolean {
  return (
    typeof PublicKeyCredential !== 'undefined' &&
    typeof PublicKeyCredential.parseCreationOptionsFromJSON === 'function'
  );
}

export async function addPasskey(name: string): Promise<void> {
  const { challengeId, options } = await startPasskeyRegistration();
  const credential = await navigator.credentials.create({
    publicKey: PublicKeyCredential.parseCreationOptionsFromJSON(options.publicKey)
  });
  await finishPasskeyRegistration(challengeId, name, toJson(credential));
  localStorage.setItem(USED_KEY, '1');
}

export async function signInWithPasskey(): Promise<LoginResponse> {
  const { challengeId, options } = await startPasskeyLogin();
  const credential = await navigator.credentials.get({
    publicKey: PublicKeyCredential.parseRequestOptionsFromJSON(options.publicKey)
  });
  const session = await finishPasskeyLogin(challengeId, toJson(credential));
  localStorage.setItem(USED_KEY, '1');
  return session;
}

/** Closing the browser's passkey prompt is a choice, not a failure to report. */
export function wasDismissed(err: unknown): boolean {
  return err instanceof DOMException && err.name === 'NotAllowedError';
}

function toJson(credential: Credential | null): PasskeyJson {
  if (!(credential instanceof PublicKeyCredential)) throw new Error('No passkey was provided');
  return credential.toJSON();
}
