import type { BBox } from '../domain/SceneOrigin';

export interface OverpassNodeGeom {
  lat: number;
  lon: number;
}

export interface OverpassElement {
  type: 'way' | 'node' | 'relation';
  id: number;
  lat?: number;
  lon?: number;
  tags?: Record<string, string>;
  geometry?: OverpassNodeGeom[];
  members?: Array<{
    type: string;
    ref: number;
    role: string;
    geometry?: OverpassNodeGeom[];
    lat?: number;
    lon?: number;
  }>;
}

export interface OverpassResponse {
  elements: OverpassElement[];
  remark?: string;
  source?: "overpass" | "osm-map";
}

const ENDPOINTS = [
  'https://overpass.private.coffee/api/interpreter',
  'https://overpass-api.de/api/interpreter',
];

const DEFAULT_TIMEOUT_MS = 22_000;

export function validOsmBounds(bbox: BBox | null | undefined): bbox is BBox {
  if (!bbox || ![bbox.south, bbox.west, bbox.north, bbox.east].every(Number.isFinite)) return false;
  const { south, west, north, east } = bbox;
  const width = (east - west) * 111_320 * Math.cos((south + north) * Math.PI / 360);
  return south >= -80 && north <= 84 && west >= -180 && east <= 180 &&
    south < north && west < east && (north - south) * 111_320 <= 5100 && width <= 5100;
}

function padBbox(bbox: BBox, padDeg = 0.0015): BBox {
  return {
    south: bbox.south - padDeg,
    west: bbox.west - padDeg,
    north: bbox.north + padDeg,
    east: bbox.east + padDeg,
  };
}

function buildQuery(bbox: BBox): string {
  const b = padBbox(bbox);
  const bb = `${b.south},${b.west},${b.north},${b.east}`;
  return `
[out:json][timeout:18];
(
  way["building"](${bb});
  way["highway"](${bb});
  way["natural"="water"](${bb});
  way["waterway"="riverbank"](${bb});
  way["landuse"="reservoir"](${bb});
  way["landuse"="basin"](${bb});
  way["natural"="bay"](${bb});
  way["leisure"="park"](${bb});
  way["leisure"="garden"](${bb});
  way["leisure"="pitch"](${bb});
  way["landuse"="grass"](${bb});
  way["landuse"="forest"](${bb});
  way["landuse"="meadow"](${bb});
  way["landuse"="recreation_ground"](${bb});
  way["landuse"="village_green"](${bb});
  way["landuse"="orchard"](${bb});
  way["natural"="wood"](${bb});
  way["natural"="scrub"](${bb});
  way["natural"="grassland"](${bb});
  node["natural"="tree"](${bb});
  relation["type"="multipolygon"]["natural"="water"](${bb});
  relation["type"="multipolygon"]["waterway"="riverbank"](${bb});
  relation["type"="multipolygon"]["landuse"="reservoir"](${bb});
  relation["type"="multipolygon"]["leisure"="park"](${bb});
  relation["type"="multipolygon"]["landuse"="forest"](${bb});
);
out geom;
`.trim();
}

export class OverpassError extends Error {
  constructor(
    message: string,
    public readonly status?: number,
    public readonly endpoint?: string
  ) {
    super(message);
    this.name = 'OverpassError';
  }
}

type OsmMapElement = OverpassElement & { nodes?: number[] };

async function fetchOsmMap(bbox: BBox, signal: AbortSignal): Promise<OverpassResponse> {
  const url = new URL('https://api.openstreetmap.org/api/0.6/map.json');
  url.searchParams.set('bbox', [bbox.west, bbox.south, bbox.east, bbox.north].join(','));
  const response = await fetch(url, { signal });
  if (!response.ok) throw new OverpassError(`OpenStreetMap HTTP ${response.status}`, response.status);
  const { elements } = await response.json() as { elements: OsmMapElement[] };
  if (!Array.isArray(elements)) throw new OverpassError('Invalid OpenStreetMap response');

  const points = new Map<number, OverpassNodeGeom>();
  for (const element of elements) {
    if (element.type === 'node' && element.lat != null && element.lon != null) {
      points.set(element.id, { lat: element.lat, lon: element.lon });
    }
  }

  const features: OverpassElement[] = [];
  for (const element of elements) {
    const { type, id, tags, nodes, members, lat, lon } = element;
    if (type === 'way' && nodes) {
      const geometry = nodes.map(ref => points.get(ref));
      if (geometry.every(point => point !== undefined)) features.push({ type, id, tags, geometry });
    } else if (type === 'node' && tags?.natural === 'tree') {
      features.push({ type, id, tags, lat, lon });
    } else if (type === 'relation' && tags?.type === 'multipolygon') {
      features.push({ type, id, tags, members });
    }
  }

  return { elements: features, source: 'osm-map' };
}

export async function queryOverpass(
  bbox: BBox,
  options?: { signal?: AbortSignal; timeoutMs?: number }
): Promise<OverpassResponse> {
  if (!validOsmBounds(bbox)) throw new OverpassError("Select an area up to 5 km wide and tall within the map bounds.", 400);
  const query = buildQuery(bbox);
  const timeoutMs = options?.timeoutMs ?? DEFAULT_TIMEOUT_MS;
  let lastError: Error | null = null;

  for (const endpoint of ENDPOINTS) {
    options?.signal?.throwIfAborted();
    const controller = new AbortController();
    const onAbort = () => controller.abort();
    options?.signal?.addEventListener('abort', onAbort);
    const timer = setTimeout(() => controller.abort(), timeoutMs);

    try {
      const url = new URL(endpoint);
      url.searchParams.set('data', query);
      const res = await fetch(url, { signal: controller.signal });

      if (!res.ok) {
        lastError = new OverpassError(`Overpass HTTP ${res.status}`, res.status, endpoint);
        continue;
      }

      const data = (await res.json()) as OverpassResponse;
      if (!Array.isArray(data.elements) || data.remark) {
        lastError = new OverpassError('Overpass returned incomplete data', undefined, endpoint);
        continue;
      }
      return { elements: data.elements, source: 'overpass' };
    } catch (err) {
      options?.signal?.throwIfAborted();
      if (err instanceof Error && err.name === 'AbortError') {
        lastError = new OverpassError('Request timed out or aborted', undefined, endpoint);
      } else {
        lastError = new OverpassError('Could not reach Overpass', undefined, endpoint);
      }
    } finally {
      clearTimeout(timer);
      options?.signal?.removeEventListener('abort', onAbort);
    }
  }

  const fallbackTimeout = AbortSignal.timeout(timeoutMs);
  const signal = options?.signal ? AbortSignal.any([options.signal, fallbackTimeout]) : fallbackTimeout;
  try {
    return await fetchOsmMap(bbox, signal);
  } catch (error) {
    options?.signal?.throwIfAborted();
    if (error instanceof OverpassError && error.status === 400) {
      throw new OverpassError('This map area has too much data. Zoom in and import a smaller area.', 400);
    }
    throw new OverpassError(`${lastError?.message ?? 'Map servers unavailable'}. Try a smaller area or retry in a moment.`);
  }
}
