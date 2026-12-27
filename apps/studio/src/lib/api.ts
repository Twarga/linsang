import type {
  ExtractedDocument,
  HumanVoiceResponse,
  KbQueryResponse,
  RouteResponse,
  SiteForgeResponse,
  TelemetryResponse,
} from './types';

function isTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

async function callDaemon<T>(
  method: 'GET' | 'POST',
  path: string,
  body?: unknown,
): Promise<T> {
  if (isTauri()) {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<T>('daemon_call', {
      method,
      path,
      body: body ?? null,
    });
  }

  const res = await fetch(`/api${path}`, {
    method,
    headers: body !== undefined ? { 'Content-Type': 'application/json' } : undefined,
    body: body !== undefined ? JSON.stringify(body) : undefined,
  });
  const text = await res.text();
  const parsed = text ? JSON.parse(text) : {};
  if (!res.ok) {
    throw new Error(parsed.error || `HTTP ${res.status}`);
  }
  return parsed as T;
}

export const api = {
  health: () => callDaemon<{ ok: boolean }>('GET', '/health'),
  telemetry: () => callDaemon<TelemetryResponse>('GET', '/telemetry'),
  packs: () => callDaemon<{ packs: string[] }>('GET', '/packs'),
  installPack: (id: string, path: string) =>
    callDaemon<{ id: string; generation: string }>('POST', '/packs/install', { id, path }),
  route: (text: string) => callDaemon<RouteResponse>('POST', '/v1/route', { text }),
  siteGenerate: (prompt: string) =>
    callDaemon<SiteForgeResponse>('POST', '/v1/siteforge/generate', { prompt }),
  sitePatch: (prompt: string) =>
    callDaemon<SiteForgeResponse>('POST', '/v1/siteforge/patch', { prompt }),
  siteUndo: () => callDaemon<SiteForgeResponse>('POST', '/v1/siteforge/undo'),
  docExtract: (text: string, format: 'json' | 'csv' = 'json') =>
    callDaemon<ExtractedDocument | { csv: string }>('POST', '/v1/docvault/extract', {
      text,
      format,
    }),
  humanWrite: (prompt: string) =>
    callDaemon<HumanVoiceResponse>('POST', '/v1/humanvoice/write', { prompt }),
  kbQuery: (query: string, max_tokens = 450) =>
    callDaemon<KbQueryResponse>('POST', '/v1/kb/query', { query, max_tokens }),
  sandboxEval: (script: string, input: unknown) =>
    callDaemon<unknown>('POST', '/v1/sandbox/eval', { script, input }),
};

export function isTauriRuntime(): boolean {
  return isTauri();
}
