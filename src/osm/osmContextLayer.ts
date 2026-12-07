import * as THREE from 'three';
import polygonClipping, { type Polygon, type Pair } from 'polygon-clipping';
import type { OverpassElement, OverpassResponse } from './overpassClient';
import { projectRingToLocal, projectToLocal } from './projection';
import type { SceneOrigin, Point2D, BBox } from '../domain/SceneOrigin';
import {
  roundOffsetPolyline,
  corridorPolygon,
  clipPolygonToRect,
  clipPolylineToRect,
  simplifyPolyline,
  type Rect,
} from '../geometry/polylineOffset';
import { roadProfile, isFootOnly } from './roadDefaults';
import {
  facadeStyleFromBuildingTag,
  getFacadeMaterial,
  getRoofMaterial,
  ringPerimeter,
  applyFacadeUVs,
  facadeRepeat,
  type FacadeQuality,
} from '../render/buildingFacades';

const DEFAULT_BUILDING_HEIGHT_M = 9;
const FLOOR_HEIGHT_M = 3.3;

export interface OsmContextMeshes {
  group: THREE.Group;
  buildingCount: number;
  roadCount: number;
  waterCount: number;
  greenCount: number;
  treeCount: number;
  clipRect: Rect;
}

export interface OsmBuildOptions {
  quality?: FacadeQuality;
  showTrees?: boolean;
}

function localToWorld(p: Point2D, yUp = 0): THREE.Vector3 {
  return new THREE.Vector3(p.x, yUp, -p.y);
}

function bboxToLocalRect(bbox: BBox, origin: SceneOrigin, padM = 2): Rect {
  const corners = [bbox.south, bbox.north].flatMap(lat =>
    [bbox.west, bbox.east].map(lon => projectToLocal(lat, lon, origin))
  );
  return {
    minX: Math.min(...corners.map(p => p.x)) - padM,
    maxX: Math.max(...corners.map(p => p.x)) + padM,
    minY: Math.min(...corners.map(p => p.y)) - padM,
    maxY: Math.max(...corners.map(p => p.y)) + padM,
  };
}

function buildingHeightM(tags: Record<string, string>): number {
  const height = tags.height?.trim().match(/^(\d+(?:\.\d+)?)\s*(m|ft|')?$/i);
  if (height && Number(height[1]) > 0) {
    return Number(height[1]) * (height[2] === 'ft' || height[2] === "'" ? 0.3048 : 1);
  }
  const levels = Number(tags['building:levels']);
  return Number.isFinite(levels) && levels > 0 ? levels * FLOOR_HEIGHT_M : DEFAULT_BUILDING_HEIGHT_M;
}

function ringToShape(ring: Point2D[]): THREE.Shape | null {
  if (ring.length < 3) return null;
  const shape = new THREE.Shape();
  shape.moveTo(ring[0].x, ring[0].y);
  for (let i = 1; i < ring.length; i++) shape.lineTo(ring[i].x, ring[i].y);
  shape.closePath();
  return shape;
}

function flatMeshFromRing(
  ring: Point2D[],
  yUp: number,
  mat: THREE.Material,
  holes?: Point2D[][]
): THREE.Mesh | null {
  const shape = ringToShape(ring);
  if (!shape) return null;
  if (holes) {
    for (const h of holes) {
      if (h.length < 3) continue;
      const path = new THREE.Path();
      path.moveTo(h[0].x, h[0].y);
      for (let i = 1; i < h.length; i++) path.lineTo(h[i].x, h[i].y);
      path.closePath();
      shape.holes.push(path);
    }
  }
  const geom = new THREE.ShapeGeometry(shape);
  geom.rotateX(-Math.PI / 2);
  geom.translate(0, yUp, 0);
  const mesh = new THREE.Mesh(geom, mat);
  mesh.receiveShadow = true;
  mesh.userData.nonPickable = true;
  return mesh;
}

function pointInPoly(px: number, py: number, ring: Point2D[]): boolean {
  let inside = false;
  for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
    const xi = ring[i].x, yi = ring[i].y;
    const xj = ring[j].x, yj = ring[j].y;
    if ((yi > py) !== (yj > py) && px < ((xj - xi) * (py - yi)) / (yj - yi + 1e-12) + xi) {
      inside = !inside;
    }
  }
  return inside;
}

function wayToLocalRing(el: OverpassElement, origin: SceneOrigin): Point2D[] | null {
  if (!el.geometry || el.geometry.length < 2) return null;
  return projectRingToLocal(
    el.geometry.map((g) => ({ lat: g.lat, lon: g.lon })),
    origin
  );
}

function isWater(tags: Record<string, string>): boolean {
  if (tags.natural === 'water') return true;
  if (tags.waterway === 'riverbank') return true;
  if (tags.landuse === 'reservoir' || tags.landuse === 'basin') return true;
  if (tags.water === 'river' || tags.water === 'oxbow') return true;
  return false;
}

function isGreen(tags: Record<string, string>): boolean {
  if (tags.leisure === 'park' || tags.leisure === 'garden' || tags.leisure === 'pitch') return true;
  const lu = tags.landuse;
  if (lu === 'grass' || lu === 'forest' || lu === 'meadow' || lu === 'recreation_ground' || lu === 'village_green' || lu === 'orchard') return true;
  if (tags.natural === 'wood' || tags.natural === 'scrub' || tags.natural === 'grassland') return true;
  return false;
}

function polygonArea(ring: Point2D[]): number {
  let a = 0;
  for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
    a += ring[j].x * ring[i].y - ring[i].x * ring[j].y;
  }
  return Math.abs(a) * 0.5;
}

function joinRings(fragments: Point2D[][]): Point2D[][] {
  const rings: Point2D[][] = [];
  const remaining = fragments.slice();
  const same = (a: Point2D, b: Point2D) => Math.hypot(a.x - b.x, a.y - b.y) < 0.01;
  while (remaining.length) {
    let ring = remaining.pop()!;
    while (!same(ring[0], ring[ring.length - 1])) {
      const end = ring[ring.length - 1];
      const index = remaining.findIndex(part => same(end, part[0]) || same(end, part[part.length - 1]));
      if (index < 0) break;
      const [part] = remaining.splice(index, 1);
      const next = same(end, part[0]) ? part : part.slice().reverse();
      ring = ring.concat(next.slice(1));
    }
    if (ring.length >= 4 && same(ring[0], ring[ring.length - 1])) rings.push(ring);
  }
  return rings;
}

function addPolygonMeshes(
  ring: Point2D[],
  rect: Rect,
  yUp: number,
  mat: THREE.Material,
  group: THREE.Group,
  holes: Point2D[][] = []
): boolean {
  const polygon: Polygon = [ring, ...holes].map(points => points.map(p => [p.x, p.y] as Pair));
  const bounds: Polygon = [[
    [rect.minX, rect.minY], [rect.maxX, rect.minY], [rect.maxX, rect.maxY], [rect.minX, rect.maxY],
  ]];
  let added = false;
  try {
    for (const result of polygonClipping.intersection(polygon, bounds)) {
      const [outer, ...inner] = result.map(points => points.map(([x, y]) => ({ x, y })));
      if (polygonArea(outer) < 8) continue;
      const mesh = flatMeshFromRing(outer, yUp, mat, inner);
      if (mesh) {
        group.add(mesh);
        added = true;
      }
    }
  } catch (error) {
    console.warn('Skipping an invalid OSM area', error);
  }
  return added;
}

function dashedCenterLine(centerline: Point2D[], yUp: number, positions: number[]): void {
  const pts = simplifyPolyline(centerline, 0.5);
  const dash = 2.5;
  const gap = 2.0;
  let remaining = 0;
  let drawing = true;
  for (let i = 0; i < pts.length - 1; i++) {
    let a = pts[i];
    const b = pts[i + 1];
    let segLen = Math.hypot(b.x - a.x, b.y - a.y);
    if (segLen < 1e-6) continue;
    const dx = (b.x - a.x) / segLen;
    const dy = (b.y - a.y) / segLen;
    while (segLen > 1e-6) {
      const need = drawing ? dash - remaining : gap - remaining;
      const step = Math.min(need, segLen);
      const nx = a.x + dx * step;
      const ny = a.y + dy * step;
      if (drawing) {
        const wa = localToWorld(a, yUp);
        const wb = localToWorld({ x: nx, y: ny }, yUp);
        positions.push(wa.x, wa.y, wa.z, wb.x, wb.y, wb.z);
      }
      a = { x: nx, y: ny };
      segLen -= step;
      remaining += step;
      const limit = drawing ? dash : gap;
      if (remaining >= limit - 1e-6) {
        remaining = 0;
        drawing = !drawing;
      }
    }
  }
}

export function buildOsmContextLayer(
  data: OverpassResponse,
  origin: SceneOrigin,
  bbox: BBox,
  options?: OsmBuildOptions
): OsmContextMeshes {
  const quality = (options?.quality ?? 'med') as FacadeQuality;
  const showTrees = options?.showTrees ?? true;
  const group = new THREE.Group();
  group.name = 'OsmContextLayer';
  group.userData.nonPickable = true;
  const clipRect = bboxToLocalRect(bbox, origin, 5);

  const waterMat = new THREE.MeshStandardMaterial({
    color: '#466c78', roughness: 0.38,
  });
  const greenMat = new THREE.MeshStandardMaterial({
    color: '#72875a', roughness: 0.96,
  });
  const asphaltMat = new THREE.MeshStandardMaterial({
    color: '#4d4e4e', roughness: 0.94,
  });
  const footMat = new THREE.MeshStandardMaterial({
    color: '#a39c8b', roughness: 0.9, metalness: 0,
  });

  let buildingCount = 0;
  let roadCount = 0;
  let waterCount = 0;
  let greenCount = 0;
  const treePositions: THREE.Vector3[] = [];
  const lampPositions: Point2D[] = [];
  const lanePositions: number[] = [];
  const roadSurfaces: { ring: Point2D[]; foot: boolean; tags: Record<string, string>; id: string }[] = [];
  const ways = new Map(data.elements.filter(el => el.type === "way").map(el => [el.id, el]));

  for (const el of data.elements) {
    if (!el.tags) continue;

    if (el.type === 'node' && el.tags.natural === 'tree') {
      if (el.lat != null && el.lon != null) {
        const p = projectToLocal(el.lat, el.lon, origin);
        if (p.x >= clipRect.minX && p.x <= clipRect.maxX && p.y >= clipRect.minY && p.y <= clipRect.maxY) {
          treePositions.push(localToWorld(p, 0));
        }
      }
      continue;
    }

    if (el.type === 'relation' && el.members) {
      const outers: Point2D[][] = [];
      const inners: Point2D[][] = [];
      for (const m of el.members) {
        if (m.type !== 'way') continue;
        if (m.role !== 'outer' && m.role !== 'inner') continue;
        let ring: Point2D[] | null = null;
        if (m.geometry && m.geometry.length >= 2) {
          ring = projectRingToLocal(m.geometry.map((g) => ({ lat: g.lat, lon: g.lon })), origin);
        } else {
          const way = ways.get(m.ref);
          if (way) ring = wayToLocalRing(way, origin);
        }
        if (!ring || ring.length < 2) continue;
        if (m.role === 'outer') outers.push(ring);
        else inners.push(ring);
      }
      const water = isWater(el.tags);
      if (!water && !isGreen(el.tags)) continue;
      const holes = joinRings(inners);
      for (const ring of joinRings(outers)) {
        const containedHoles = holes.filter(hole => pointInPoly(hole[0].x, hole[0].y, ring));
        if (addPolygonMeshes(ring, clipRect, water ? -0.02 : 0.015, water ? waterMat : greenMat, group, containedHoles)) {
          if (water) waterCount++;
          else greenCount++;
        }
      }
      continue;
    }

    if (el.type !== 'way') continue;
    const tags = el.tags;

    if (tags.building) {
      const ring = wayToLocalRing(el, origin);
      if (!ring || ring.length < 3) continue;
      const clipped = clipPolygonToRect(ring, clipRect);
      if (clipped.length < 3) continue;
      const shape = ringToShape(clipped);
      if (!shape) continue;
      const height = buildingHeightM(tags);
      const style = facadeStyleFromBuildingTag(tags.building);
      const peri = ringPerimeter(clipped);
      const { repU, repV } = facadeRepeat(style, peri, height);
      const geom = new THREE.ExtrudeGeometry(shape, { depth: height, bevelEnabled: false });
      applyFacadeUVs(geom, repU, repV);
      geom.rotateX(-Math.PI / 2);
      const wallMat = getFacadeMaterial(style, peri * 0.35, height, quality);
      const mesh = new THREE.Mesh(geom, wallMat);
      mesh.userData.nonPickable = false;
      mesh.name = 'building-wall';
      mesh.castShadow = true;
      mesh.receiveShadow = true;
      mesh.userData.facadeStyle = style;
      mesh.userData.buildingHeight = height;
      mesh.userData.perimeter = peri;

      const bldg = new THREE.Group();
      bldg.name = `building-${el.id}`;
      bldg.userData.nonPickable = false;
      bldg.userData.osmId = el.id;
      bldg.userData.kind = 'building';
      bldg.userData.osmTags = tags;
      bldg.add(mesh);

      const roofMesh = flatMeshFromRing(clipped, height + 0.06, getRoofMaterial(style));
      if (roofMesh) {
        roofMesh.name = 'building-roof';
        roofMesh.userData.nonPickable = true;
        roofMesh.userData.kind = 'building';
        roofMesh.userData.osmId = el.id;
        bldg.add(roofMesh);
      }
      group.add(bldg);
      buildingCount++;
      continue;
    }

    if (tags.highway) {
      const ring = wayToLocalRing(el, origin);
      if (!ring || ring.length < 2) continue;
      if (quality === 'low' && (isFootOnly(tags.highway) || tags.highway === 'service' || tags.highway === 'track')) continue;
      const profile = roadProfile(tags.highway, tags);
      const foot = isFootOnly(tags.highway);
      for (const seg of clipPolylineToRect(ring, clipRect)) {
        if (seg.length < 2) continue;
        const clean = simplifyPolyline(seg, 0.8);
        if (clean.length < 2) continue;
        const half = profile.widthM / 2;
        const { left, right } = roundOffsetPolyline(clean, half);
        if (left.length >= 2 && right.length >= 2) {
          const carriage = corridorPolygon(left, right);
          if (carriage.length >= 3 && polygonArea(carriage) > 1) {
            roadSurfaces.push({ ring: carriage, foot, tags, id: `${el.id}:${roadSurfaces.length}` });
            roadCount++;
          }
        }
        if (quality !== 'low' && profile.centerLine && profile.lanes >= 2) dashedCenterLine(clean, 0.13, lanePositions);
        if (!foot) {
          if (tags.highway !== 'service') {
            let distance = 14;
            for (let i = 1; i < clean.length; i++) {
              const a = clean[i - 1];
              const b = clean[i];
              const length = Math.hypot(b.x - a.x, b.y - a.y);
              if (!length) continue;
              while (distance < length) {
                const f = distance / length;
                const offset = (half + 1.4) / length;
                lampPositions.push({
                  x: a.x + (b.x - a.x) * f - (b.y - a.y) * offset,
                  y: a.y + (b.y - a.y) * f + (b.x - a.x) * offset,
                });
                distance += 28;
              }
              distance -= length;
            }
          }
        }
      }
      continue;
    }

    if (isWater(tags)) {
      const ring = wayToLocalRing(el, origin);
      if (!ring || ring.length < 3) continue;
      if (addPolygonMeshes(ring, clipRect, -0.02, waterMat, group)) waterCount++;
      continue;
    }

    if (isGreen(tags)) {
      const ring = wayToLocalRing(el, origin);
      if (!ring || ring.length < 3) continue;
      if (addPolygonMeshes(ring, clipRect, 0.015, greenMat, group)) {
        greenCount++;
        if (ring.length >= 4 && (tags.landuse === 'forest' || tags.natural === 'wood')) {
          const step = Math.max(1, Math.floor(ring.length / 6));
          for (let i = 0; i < ring.length; i += step) {
            const p = ring[i];
            if (p.x >= clipRect.minX && p.x <= clipRect.maxX && p.y >= clipRect.minY && p.y <= clipRect.maxY) {
              treePositions.push(localToWorld(p, 0));
            }
          }
        }
      }
    }
  }

  for (const { ring, foot, tags, id } of roadSurfaces) {
    const mesh = flatMeshFromRing(ring, foot ? 0.07 : 0.10, foot ? footMat : asphaltMat);
    if (!mesh) continue;
    mesh.userData = { kind: 'road', osmTags: tags, nonPickable: false, osmId: 'road-' + id };
    group.add(mesh);
  }

  if (quality !== 'low' && lanePositions.length > 0) {
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.Float32BufferAttribute(lanePositions, 3));
    const lines = new THREE.LineSegments(
      g,
      new THREE.LineBasicMaterial({ color: '#c8c4a8', transparent: true, opacity: 0.55 })
    );
    lines.userData.nonPickable = true;
    group.add(lines);
  }

  const treeCount = showTrees ? Math.min(treePositions.length, 800) : 0;
  if (treeCount > 0) {
    const trunks = new THREE.InstancedMesh(
      new THREE.CylinderGeometry(0.13, 0.23, 3.1, 7),
      new THREE.MeshStandardMaterial({ color: '#655044', roughness: 1 }),
      treeCount
    );
    const crowns = new THREE.InstancedMesh(
      new THREE.IcosahedronGeometry(1, 2),
      new THREE.MeshStandardMaterial({ color: '#ffffff', roughness: 0.98 }),
      treeCount * 3
    );
    const pose = new THREE.Object3D();
    const foliage = ['#546944', '#677d48', '#4b6348', '#788454'].map(color => new THREE.Color(color));
    for (let i = 0; i < treeCount; i++) {
      const pos = treePositions[i];
      const size = 0.72 + (Math.abs(Math.sin(pos.x * 17.31 + pos.z * 9.17)) * 0.9);
      pose.rotation.set(0, i * 2.39, 0);
      pose.position.set(pos.x, 1.55 * size, pos.z);
      pose.scale.setScalar(size);
      pose.updateMatrix();
      trunks.setMatrixAt(i, pose.matrix);
      for (let branch = 0; branch < 3; branch++) {
        const angle = i * 2.39 + branch * 2.09;
        pose.position.set(pos.x + Math.cos(angle) * size, (4.1 + branch * 0.38) * size, pos.z + Math.sin(angle) * size);
        pose.scale.set(1.8 * size, (1.55 + branch * 0.2) * size, 1.65 * size);
        pose.updateMatrix();
        const index = i * 3 + branch;
        crowns.setMatrixAt(index, pose.matrix);
        crowns.setColorAt(index, foliage[(i + branch) % foliage.length]);
      }
    }
    trunks.userData.nonPickable = true;
    crowns.userData.nonPickable = true;
    crowns.castShadow = true;
    crowns.receiveShadow = true;
    group.add(trunks, crowns);
  }

  if (lampPositions.length > 0) {
    const maxLamps = Math.min(lampPositions.length, 120);
    const poleGeom = new THREE.CylinderGeometry(0.06, 0.08, 5.5, 5);
    const headGeom = new THREE.SphereGeometry(0.22, 6, 5);
    const poleMat = new THREE.MeshStandardMaterial({ color: '#2a2a2c', roughness: 0.7, metalness: 0.4 });
    const headMat = new THREE.MeshStandardMaterial({
      color: '#f5e6c8',
      emissive: new THREE.Color('#ffc878'),
      emissiveIntensity: 0.35,
      roughness: 0.4,
    });
    const lampGroup = new THREE.Group();
    lampGroup.name = 'StreetLamps';
    lampGroup.visible = quality === 'high';
    lampGroup.userData.kind = 'street-lamps';
    for (let i = 0; i < maxLamps; i++) {
      const p = lampPositions[i];
      const w = localToWorld(p, 0);
      const pole = new THREE.Mesh(poleGeom, poleMat);
      pole.position.set(w.x, 2.75, w.z);
      pole.userData.nonPickable = true;
      lampGroup.add(pole);
      const head = new THREE.Mesh(headGeom, headMat);
      head.position.set(w.x, 5.6, w.z);
      head.userData.nonPickable = true;
      head.userData.kind = 'street-lamp-head';
      lampGroup.add(head);
      if (i >= 12) continue;
      const light = new THREE.PointLight('#ffc878', 0.0, 28, 2);
      light.position.set(w.x, 5.4, w.z);
      light.userData.kind = 'street-lamp-light';
      light.userData.baseIntensity = 1.2;
      lampGroup.add(light);
    }
    group.add(lampGroup);
  }

  return { group, buildingCount, roadCount, waterCount, greenCount, treeCount, clipRect };
}

export function disposeOsmContextLayer(group: THREE.Group): void {
  group.traverse((obj) => {
    if (obj instanceof THREE.Mesh || obj instanceof THREE.LineSegments) {
      obj.geometry?.dispose();
      const mat = obj.material;
      if (Array.isArray(mat)) mat.forEach((x) => x.dispose());
      else (mat as THREE.Material)?.dispose();
    }
  });
}
