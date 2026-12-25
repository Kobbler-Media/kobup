import type {
  LoginResponse,
  MeResponse,
  Project,
  ProjectDetail,
  CreateProjectInput,
  UpdateProjectInput,
  Channel,
  Release,
  Artifact,
  Device,
  GithubSource,
  GithubStatus,
  Invite,
  InvitedApp,
  ApiToken,
  User,
  Role,
  LatestRelease,
  Passkey,
  PasskeyChallenge,
  PasskeyJson,
  SharedProject,
  ShareLink
} from '#lib/types.js';

const apiBase = import.meta.env.VITE_API_BASE_URL || '';

/** Resolves a server-relative path such as an icon URL. */
export function assetUrl(path: string): string {
  return `${apiBase}${path}`;
}

function buildQueryString(
  params: Record<string, string | number | boolean | undefined | null>
): string {
  const searchParams = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value !== undefined && value !== null && value !== '') {
      searchParams.set(key, String(value));
    }
  }
  const qs = searchParams.toString();
  return qs ? `?${qs}` : '';
}

export class ApiError extends Error {
  constructor(
    public status: number,
    message: string
  ) {
    super(message);
    this.name = 'ApiError';
  }
}

type FetchOptions = Parameters<typeof fetch>[1];

async function request<T>(path: string, options: FetchOptions = {}): Promise<T> {
  const headers: Record<string, string> = {};
  // Only set Content-Type for non-FormData bodies
  if (options.body && !(options.body instanceof FormData)) {
    headers['Content-Type'] = 'application/json';
  }
  const response = await fetch(`${apiBase}${path}`, {
    ...options,
    credentials: 'include',
    headers: {
      ...headers,
      ...options.headers
    }
  });

  if (!response.ok) {
    let message = `Request failed: ${response.status}`;
    try {
      const error = await response.json();
      if (typeof error?.message === 'string' && error.message.trim()) {
        message = error.message.trim();
      }
    } catch {
      try {
        const text = await response.text();
        if (text.trim()) {
          message = text.trim();
        } else if (response.statusText) {
          message = response.statusText;
        }
      } catch {
        if (response.statusText) {
          message = response.statusText;
        }
      }
    }
    throw new ApiError(response.status, message);
  }

  const contentLength = response.headers.get('content-length');
  if (response.status === 204 || contentLength === '0') {
    return undefined as T;
  }

  const text = await response.text();
  if (!text) {
    return undefined as T;
  }

  return JSON.parse(text);
}

// Auth
export async function login(email: string, password: string): Promise<LoginResponse> {
  return request('/api/v1/admin/login', {
    method: 'POST',
    body: JSON.stringify({ email, password })
  });
}

export async function logout(): Promise<void> {
  return request('/api/v1/admin/logout', { method: 'POST' });
}

export async function me(): Promise<MeResponse> {
  return request('/api/v1/admin/me');
}

export async function changeEmail(email: string): Promise<void> {
  return request('/api/v1/admin/me/email', {
    method: 'PUT',
    body: JSON.stringify({ email })
  });
}

export async function changePassword(currentPassword: string, newPassword: string): Promise<void> {
  return request('/api/v1/admin/me/password', {
    method: 'PUT',
    body: JSON.stringify({ currentPassword, newPassword })
  });
}

export async function resetUserPassword(userId: string, password: string): Promise<void> {
  return request(`/api/v1/admin/users/${userId}/password`, {
    method: 'PUT',
    body: JSON.stringify({ password })
  });
}

// Passkeys
export async function listPasskeys(): Promise<Passkey[]> {
  return request('/api/v1/admin/passkeys');
}

export async function deletePasskey(id: string): Promise<void> {
  return request(`/api/v1/admin/passkeys/${id}`, { method: 'DELETE' });
}

export async function startPasskeyRegistration(): Promise<
  PasskeyChallenge<PublicKeyCredentialCreationOptionsJSON>
> {
  return request('/api/v1/admin/passkeys/register/start', { method: 'POST' });
}

export async function finishPasskeyRegistration(
  challengeId: string,
  name: string,
  credential: PasskeyJson
): Promise<void> {
  return request('/api/v1/admin/passkeys/register/finish', {
    method: 'POST',
    body: JSON.stringify({ challengeId, name, credential })
  });
}

export async function startPasskeyLogin(): Promise<
  PasskeyChallenge<PublicKeyCredentialRequestOptionsJSON>
> {
  return request('/api/v1/admin/login/passkey/start', { method: 'POST' });
}

export async function finishPasskeyLogin(
  challengeId: string,
  credential: PasskeyJson
): Promise<LoginResponse> {
  return request('/api/v1/admin/login/passkey/finish', {
    method: 'POST',
    body: JSON.stringify({ challengeId, credential })
  });
}

// Projects
export async function listProjects(): Promise<Project[]> {
  return request('/api/v1/admin/projects');
}

export async function getProject(id: string): Promise<ProjectDetail> {
  return request(`/api/v1/admin/projects/${id}`);
}

export async function createProject(data: CreateProjectInput): Promise<Project> {
  return request('/api/v1/admin/projects', {
    method: 'POST',
    body: JSON.stringify(data)
  });
}

export async function updateProject(id: string, data: UpdateProjectInput): Promise<Project> {
  return request(`/api/v1/admin/projects/${id}`, {
    method: 'PATCH',
    body: JSON.stringify(data)
  });
}

export async function deleteProject(id: string): Promise<void> {
  return request(`/api/v1/admin/projects/${id}`, { method: 'DELETE' });
}

// Channels
export async function createChannel(projectId: string, name: string): Promise<Channel> {
  return request(`/api/v1/admin/projects/${projectId}/channels`, {
    method: 'POST',
    body: JSON.stringify({ name })
  });
}

export async function deleteChannel(projectId: string, channelId: string): Promise<void> {
  return request(`/api/v1/admin/projects/${projectId}/channels/${channelId}`, {
    method: 'DELETE'
  });
}

// Releases
export async function listReleases(projectId: string): Promise<Release[]> {
  return request(`/api/v1/admin/projects/${projectId}/releases`);
}

export async function uploadApks(
  projectId: string,
  files: File[],
  channel: string,
  releaseNotes?: string,
  publish?: boolean
): Promise<{ release: Omit<Release, 'artifacts'>; artifacts: Artifact[] }> {
  const formData = new FormData();
  for (const file of files) formData.append('apk', file);
  formData.append('channel', channel);
  if (releaseNotes) formData.append('release_notes', releaseNotes);
  if (publish) formData.append('publish', 'true');
  return request(`/api/v1/admin/projects/${projectId}/upload`, {
    method: 'POST',
    body: formData
  });
}

export async function publishRelease(releaseId: string): Promise<void> {
  return request(`/api/v1/admin/releases/${releaseId}/publish`, { method: 'POST' });
}

export async function deleteRelease(releaseId: string): Promise<void> {
  return request(`/api/v1/admin/releases/${releaseId}`, { method: 'DELETE' });
}

// GitHub
function githubPath(projectId: string): string {
  return `/api/v1/admin/projects/${projectId}/ingest/github`;
}

export async function getGithubStatus(projectId: string): Promise<GithubStatus> {
  return request(githubPath(projectId));
}

export async function linkGithub(projectId: string, source: GithubSource): Promise<void> {
  return request(githubPath(projectId), { method: 'POST', body: JSON.stringify(source) });
}

export async function unlinkGithub(projectId: string): Promise<void> {
  return request(githubPath(projectId), { method: 'DELETE' });
}

export async function syncGithub(projectId: string): Promise<void> {
  return request(`${githubPath(projectId)}/sync`, { method: 'POST' });
}

export async function fetchGithubVersion(
  projectId: string,
  versionId: string
): Promise<{ status: 'ready' | 'fetching' }> {
  return request(`${githubPath(projectId)}/versions/${versionId}/fetch`, { method: 'POST' });
}

export function artifactUrl(artifactId: string): string {
  return assetUrl(`/api/v1/artifacts/${artifactId}/download`);
}

// Devices
export async function listDevices(): Promise<Device[]> {
  return request('/api/v1/admin/devices');
}

export async function removeDevice(id: string): Promise<void> {
  return request(`/api/v1/admin/devices/${id}`, { method: 'DELETE' });
}

// Tokens
export async function listTokens(): Promise<ApiToken[]> {
  return request('/api/v1/admin/tokens');
}

export async function createToken(
  name: string,
  projectId?: string
): Promise<{ token: string; id: string }> {
  return request('/api/v1/admin/tokens', {
    method: 'POST',
    body: JSON.stringify({ name, project_id: projectId })
  });
}

export async function revokeToken(id: string): Promise<void> {
  return request(`/api/v1/admin/tokens/${id}`, { method: 'DELETE' });
}

// Users
export async function listUsers(): Promise<User[]> {
  return request('/api/v1/admin/users');
}

export async function createUser(email: string, password: string, role: Role): Promise<User> {
  return request('/api/v1/admin/users', {
    method: 'POST',
    body: JSON.stringify({ email, password, role })
  });
}

export async function deleteUser(id: string): Promise<void> {
  return request(`/api/v1/admin/users/${id}`, { method: 'DELETE' });
}

export async function setUserProjects(id: string, projectIds: string[] | null): Promise<void> {
  return request(`/api/v1/admin/users/${id}/projects`, {
    method: 'PUT',
    body: JSON.stringify({ projectIds })
  });
}

// Invites
export async function listInvites(): Promise<Invite[]> {
  return request('/api/v1/admin/invites');
}

export async function createInvite(invite: {
  name: string;
  projectIds: string[];
  expiresInDays: number;
}): Promise<{ id: string; token: string }> {
  return request('/api/v1/admin/invites', { method: 'POST', body: JSON.stringify(invite) });
}

export async function deleteInvite(id: string): Promise<void> {
  return request(`/api/v1/admin/invites/${id}`, { method: 'DELETE' });
}

// Public: the token is the only credential
export async function getInvite(token: string): Promise<{ apps: InvitedApp[] }> {
  return request(`/api/v1/invite/${encodeURIComponent(token)}`);
}

export async function acceptInvite(
  token: string,
  email: string,
  password: string
): Promise<LoginResponse> {
  return request(`/api/v1/invite/${encodeURIComponent(token)}`, {
    method: 'POST',
    body: JSON.stringify({ email, password })
  });
}

// PIN login
export async function pinLoginDevice(pin: string, apiUrl: string): Promise<void> {
  return request('/api/v1/admin/pin-login/device', {
    method: 'POST',
    body: JSON.stringify({ pin, api_url: apiUrl })
  });
}

export async function pinLoginCli(pin: string, apiUrl: string): Promise<void> {
  return request('/api/v1/admin/pin-login/cli', {
    method: 'POST',
    body: JSON.stringify({ pin, api_url: apiUrl })
  });
}

// Project icon
export async function uploadProjectIcon(projectId: string, file: File): Promise<void> {
  const response = await fetch(`${apiBase}/api/v1/admin/projects/${projectId}/icon`, {
    method: 'POST',
    credentials: 'include',
    headers: { 'Content-Type': file.type || 'image/png' },
    body: file
  });
  if (!response.ok) {
    const text = await response.text().catch(() => '');
    throw new ApiError(response.status, text || `Upload failed: ${response.status}`);
  }
}

export async function resetProjectIcon(projectId: string): Promise<void> {
  return request(`/api/v1/admin/projects/${projectId}/icon`, { method: 'DELETE' });
}

// Share links
export async function listShareLinks(projectId: string): Promise<ShareLink[]> {
  return request(`/api/v1/admin/projects/${projectId}/share-links`);
}

export async function createShareLink(
  projectId: string,
  link: {
    name: string;
    channel: string;
    versionCode: number | null;
    expiresInDays: number | null;
  }
): Promise<{ id: string; token: string }> {
  return request(`/api/v1/admin/projects/${projectId}/share-links`, {
    method: 'POST',
    body: JSON.stringify(link)
  });
}

export async function deleteShareLink(id: string): Promise<void> {
  return request(`/api/v1/admin/share-links/${id}`, { method: 'DELETE' });
}

// Public: a shared project (the token is the only credential)
export async function getSharedProject(token: string): Promise<SharedProject> {
  return request(`/api/v1/share/${encodeURIComponent(token)}`);
}

// Public: latest published release for a project (no auth required)
export async function getLatestRelease(slug: string, channel?: string): Promise<LatestRelease> {
  const qs = channel ? buildQueryString({ channel }) : '';
  return request(`/api/v1/projects/${slug}/latest${qs}`);
}

// Push refresh
export async function pushRefresh(projectSlug?: string): Promise<void> {
  const qs = projectSlug ? buildQueryString({ project: projectSlug }) : '';
  return request(`/api/v1/admin/push-refresh${qs}`, { method: 'POST' });
}
