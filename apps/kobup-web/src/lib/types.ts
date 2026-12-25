export type Role = 'admin' | 'viewer';

export interface LoginResponse {
  token: string;
  role: Role;
  email: string;
}

export interface MeResponse {
  userId: string;
  email: string;
  role: Role;
}

export interface Project {
  id: string;
  slug: string;
  name: string;
  description: string;
  packageName: string;
  visibility: string;
  defaultChannel: string;
  sourceType: string;
  iconUrl: string | null;
  iconCustom: boolean;
  maxReleasesPerChannel: number | null;
  createdAt: string;
  updatedAt: string;
}

export interface ProjectDetail extends Project {
  channels: Channel[];
}

export interface Channel {
  id: string;
  projectId: string;
  name: string;
  isDefault: boolean;
  createdAt: string;
}

export interface Release {
  id: string;
  projectId: string;
  channelId: string;
  versionCode: number;
  versionName: string;
  releaseNotes: string | null;
  sourceType: string;
  publishedAt: string | null;
  createdAt: string;
  artifacts: Artifact[];
}

export interface GithubSource {
  owner: string;
  repo: string;
  releaseAssetPattern: string | null;
}

export interface GithubStatus {
  source: GithubSource | null;
  checking: boolean;
  /** Why the last check failed. */
  error: string | null;
  versions: Version[];
}

export interface Version {
  id: string;
  versionName: string;
  /** Unknown until the APK has been on this server. */
  versionCode: number | null;
  publishedAt: string | null;
  releaseNotes: string | null;
  prerelease: boolean;
  /** Whether this server has the APK, rather than only GitHub. */
  stored: boolean;
}

export interface Artifact {
  id: string;
  releaseId: string;
  fileName: string;
  packageName: string;
  sha256: string;
  sizeBytes: number;
  versionCode: number;
  versionName: string;
  supportedAbis: string[];
  isUniversal: boolean;
  createdAt: string;
}

export interface Device {
  id: string;
  deviceName: string;
  platform: string;
  sdkInt: number | null;
  abisJson: string;
  isTv: boolean;
  kobupVersion: string | null;
  appVersionCode: number | null;
  lastSeenAt: string;
  createdAt: string;
  /** Who paired it. Null for guests, and until the device next checks in. */
  userEmail: string | null;
  guest: boolean;
  sharedAs: string | null;
}

export interface ApiToken {
  id: string;
  projectId: string | null;
  name: string;
  createdAt: string;
  revokedAt: string | null;
}

export interface User {
  id: string;
  email: string;
  role: Role;
  /** The only projects they see. Null for all of them. */
  projectIds: string[] | null;
  createdAt: string;
}

export interface Invite {
  id: string;
  name: string;
  /** The names of the apps it gives access to. */
  apps: string;
  expiresAt: string;
  usedAt: string | null;
  usedBy: string | null;
  createdAt: string;
}

export interface InvitedApp {
  name: string;
  description: string;
  iconUrl: string | null;
}

export interface LatestRelease {
  projectSlug: string;
  versionName: string;
  versionCode: number;
  artifactId: string;
  downloadUrl: string;
  sha256: string;
  sizeBytes: number;
  minSdk: number | null;
  reason: string | null;
}

export interface CreateProjectInput {
  slug: string;
  name: string;
  packageName?: string;
  description?: string;
  maxReleasesPerChannel?: number | null;
}

export interface UpdateProjectInput {
  name?: string;
  description?: string;
  packageName?: string;
  visibility?: 'public' | 'private';
  maxReleasesPerChannel?: number | null;
}

export interface ShareLink {
  id: string;
  name: string;
  channel: string;
  /** Set when the link is for one version rather than the channel's latest. */
  versionName: string | null;
  /** Kobup installs following this link. */
  devices: number;
  expiresAt: string | null;
  lastUsedAt: string | null;
  createdAt: string;
}

export interface SharedDownload {
  url: string;
  sizeBytes: number;
  sha256: string;
  minSdk: number | null;
  supportedAbis: string[];
  isUniversal: boolean;
}

export interface SharedProject {
  name: string;
  description: string;
  packageName: string;
  iconUrl: string | null;
  /** Whether Kobup can keep the app up to date with this link. */
  updates: boolean;
  serverUrl: string;
  release: {
    versionName: string;
    versionCode: number;
    releaseNotes: string | null;
    publishedAt: string | null;
    downloads: SharedDownload[];
  } | null;
}

export interface Passkey {
  id: string;
  name: string;
  lastUsedAt: string | null;
  createdAt: string;
}

// lib.dom types toJSON() but not its result.
export type PasskeyJson = ReturnType<PublicKeyCredential['toJSON']>;

export interface PasskeyChallenge<T> {
  challengeId: string;
  options: { publicKey: T };
}
