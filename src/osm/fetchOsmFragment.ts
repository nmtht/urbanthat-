import type { BBox } from '../domain/SceneOrigin';
import { OverpassError, queryOverpass, type OverpassResponse } from './overpassClient';

export async function fetchOsmFragment(bbox: BBox, options?: { signal?: AbortSignal }): Promise<OverpassResponse> {
  const signal = options?.signal;
  signal?.throwIfAborted();
  if (window.urbanthat?.importOsm) {
    const data = await window.urbanthat.importOsm(bbox);
    signal?.throwIfAborted();
    return data;
  }

  const params = new URLSearchParams(Object.entries(bbox).map(([key, value]) => [key, String(value)]));
  const res = await fetch(`./api/osm?${params}`, { signal });
  if (res.headers.get('content-type')?.includes('application/json')) {
    const data = await res.json();
    if (!res.ok) throw new OverpassError(data.error ?? 'Import failed', res.status);
    if (!Array.isArray(data.elements)) throw new OverpassError('Invalid map data');
    return data;
  }
  // Static hosting may not provide the Vite middleware.
  return queryOverpass(bbox, options);
}
