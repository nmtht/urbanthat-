"""OSM worker embedded by the Territory editor."""
import hashlib
import re
from urllib.parse import urlsplit
from http.client import IncompleteRead
import json
import math
from pathlib import Path
import sys
import tempfile
import time
from urllib.parse import urlencode
from urllib.request import Request, urlopen
from urllib.error import HTTPError, URLError

if __name__ != "__main__" or "build" not in globals():
    from territory import build, ogr

if "pbf_layers" not in globals():
    from geography import pbf_layers, prepare_landscape

AGENT = "urbanthat-territory/0.1 (+https://github.com/nmtht/urbanthat-)"
FILTERS = {
    "Forests": 'way["landuse"="forest"]',
    "Water": 'way["natural"="water"]',
    "Farmland": 'way["landuse"~"^(farmland|farmyard|meadow|orchard|vineyard)$"]',
    "Places": 'node["place"~"^(city|town|village|hamlet|isolated_dwelling)$"]',
    "Main roads": 'way["highway"~"^(motorway|trunk|primary|secondary|tertiary)(_link)?$"]',
    "Rail": 'way["railway"="rail"]',
    "Rivers": 'way["waterway"~"^(river|canal|stream)$"]',
    "Local streets": 'way["highway"~"^(residential|unclassified|living_street|service)$"]',
    "Buildings": 'way["building"]["building"!="no"]',
    "Services": 'nwr["amenity"~"^(hospital|clinic|school|kindergarten|college|university|library|community_centre)$"]',
}


class Split(Exception):
    pass


class InvalidReply(Exception):
    pass


def cached(path, valid):
    try:
        if time.time()-path.stat().st_mtime < 86400:
            value = json.loads(path.read_bytes())
            if valid(value):
                return value
    except (FileNotFoundError, UnicodeError, json.JSONDecodeError):
        pass
    return None


def store_json(path, value):
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False, mode="w", encoding="utf8") as tmp:
        json.dump(value, tmp, ensure_ascii=False)
    Path(tmp.name).replace(path)


def elements_ok(items):
    return isinstance(items, list) and all(
        isinstance(item, dict) and item.get("type") in ("node", "way", "relation")
        and isinstance(item.get("id"), int) for item in items)


def hits_ok(items):
    return isinstance(items, list) and all(
        isinstance(item, dict) and isinstance(item.get("geojson"), dict)
        and "type" in item["geojson"] and "display_name" in item for item in items)


def request(url, data=None):
    req = Request(url, data, {"User-Agent": AGENT, "Accept": "application/json", "Accept-Encoding": "identity"})
    with urlopen(req, timeout=55) as response:
        info = f"{req.host} · HTTP {response.status} · {response.headers.get('Content-Type','unknown')}"
        try:
            raw = response.read(8*1024*1024+1)
        except IncompleteRead as exc:
            raise InvalidReply(f"{info} · interrupted download") from exc
        if len(raw) > 8*1024*1024:
            raise Split("Response exceeds 8 MiB")
        try:
            return json.loads(raw)
        except (json.JSONDecodeError, UnicodeError) as exc:
            kind = "empty response" if not raw.strip() else (
                "HTML/XML instead of JSON" if raw.lstrip().startswith(b"<") else "invalid or truncated JSON")
            title = re.search(rb"<title[^>]*>([^<]{1,160})</title>", raw[:4096], re.I)
            if title:
                kind += " · " + " ".join(title[1].decode("utf8","replace").split())[:80]
            final_host = urlsplit(response.geturl()).hostname if hasattr(response,"geturl") else req.host
            if final_host and final_host != req.host:
                kind += f" · redirected to {final_host}"
            raise InvalidReply(f"{info} · {kind} ({len(raw)} bytes)") from exc


def search(query):
    params = urlencode(dict(q=query, format="jsonv2", limit=6, polygon_geojson=1,
                            addressdetails=1))
    cache = Path.home()/".urbanthat"/"boundaries"
    cache.mkdir(parents=True,exist_ok=True)
    file = cache/hashlib.sha256(params.encode()).hexdigest()
    hits = cached(file, hits_ok)
    if hits is None:
        for attempt in range(2):
            time.sleep(1.1 + attempt)
            try:
                hits = request("https://nominatim.openstreetmap.org/search?"+params)
                if not hits_ok(hits):
                    raise InvalidReply("Nominatim · unexpected search response")
                store_json(file, hits)
                break
            except InvalidReply as exc:
                if attempt:
                    raise ValueError(f"{exc}. Try entering coordinates directly.") from exc
    return [dict(name=h["display_name"], geometry=h["geojson"])
            for h in hits if h["geojson"]["type"] in ("Polygon", "MultiPolygon")]


def rectangle(box):
    w,s,e,n = box
    return ogr.CreateGeometryFromWkt(f"POLYGON(({w} {s},{e} {s},{e} {n},{w} {n},{w} {s}))")


def halves(box):
    w,s,e,n = box
    if (e-w)*math.cos(math.radians((s+n)/2)) > n-s:
        return (w,s,(w+e)/2,n), ((w+e)/2,s,e,n)
    return (w,s,e,(n+s)/2), (w,(n+s)/2,e,n)


SERVERS = ("overpass-api.de", "overpass.private.coffee")


class Download:
    def __init__(self, cache):
        self.cache = cache
        self.layer = "OSM"
        self.server = 0
        self.calls = self.next = 0

    def get(self, query):
        key = self.cache / hashlib.sha256(query.encode()).hexdigest()
        split = key.with_suffix(".split")
        if split.exists() and time.time()-split.stat().st_mtime < 86400:
            raise Split("Previously oversized fragment")
        saved = cached(key, elements_ok)
        if saved is not None:
            return saved
        data = urlencode({"data":query})
        use_get = False
        for attempt in range(3):
            if self.calls >= 120:
                raise ValueError("120 requests reached. Resume later or reduce the area")
            time.sleep(max(0, self.next-time.monotonic()))
            self.calls += 1
            host = SERVERS[self.server]
            url = f"https://{host}/api/interpreter"
            print(f"{self.layer} · {host} · request {self.calls}/120", flush=True)
            self.next = time.monotonic()+2
            try:
                reply = request(url+"?"+data) if use_get else request(url,data.encode())
                if isinstance(reply, dict) and reply.get("remark"):
                    raise Split(reply["remark"])
                if not isinstance(reply, dict) or not elements_ok(reply.get("elements")):
                    raise InvalidReply(f"{host} · missing or invalid OSM elements")
                elements = reply["elements"]
                store_json(key, elements)
                return elements
            except InvalidReply as exc:
                if attempt == 2:
                    raise ValueError(f"{self.layer} · {exc}. For a small site try OSM map instead of Overpass.") from exc
                if attempt == 0:
                    self.server = 1-self.server
                else:
                    self.server = 0
                    use_get = True
                print(f"{self.layer} · invalid response · retry on {SERVERS[self.server]}", flush=True)
                time.sleep(3*(attempt+1))
            except Split:
                split.touch()
                raise
            except HTTPError as exc:
                if exc.code in (504,413):
                    split.touch()
                    raise Split(str(exc))
                if exc.code not in (429,502,503):
                    raise
                delay = (exc.headers or {}).get("Retry-After","")
                if attempt==2 or (delay and (not delay.isdigit() or int(delay)>120)):
                    raise ValueError(f"{self.layer} · {host} · HTTP {exc.code}. Retry later with the same area and path to reuse cached fragments.") from exc
                if exc.code in (502,503):
                    if attempt==0:
                        self.server = 1-self.server
                    else:
                        self.server = 0
                        use_get = True
                pause = max(10*(attempt+1),int(delay or 0))
                print(f"{self.layer} · HTTP {exc.code} · retry on {SERVERS[self.server]} in {pause}s",flush=True)
                time.sleep(pause)
            except (TimeoutError,URLError):
                if attempt==2:
                    raise
                time.sleep(3*(attempt+1))

    def fetch(self, region, layer, box, depth=0):
        self.layer = layer
        w,s,e,n = box
        if not region.Intersects(rectangle(box)):
            return
        km = max((e-w)*111*math.cos(math.radians((s+n)/2)), (n-s)*111)
        limit = {"Buildings":6,"Local streets":12,"Rivers":25}.get(layer,45)
        if km <= limit:
            mode = "center" if layer=="Services" else "geom"
            query = f"[out:json][timeout:35];{FILTERS[layer]}({s},{w},{n},{e});out body {mode};"
            try:
                yield from self.get(query)
                return
            except Split as exc:
                if km<1 or depth>=16:
                    raise ValueError(f"{layer}: reduce extent. {exc}")
        for sub in halves(box):
            yield from self.fetch(region,layer,sub,depth+1)


class SiteMap:
    """One explicit, small editing extent. Never tile the main OSM API."""
    def __init__(self, cache, box):
        w,s,e,n = box
        if max((e-w)*111.32*math.cos(math.radians((s+n)/2)), (n-s)*111.132)>4.1 or (e-w)*(n-s)>0.25:
            raise ValueError("OSM map supports a single site up to 4.1 km. Reduce the area.")
        url = "https://api.openstreetmap.org/api/0.6/map.json?bbox="+",".join(map(str,box))
        key = cache/hashlib.sha256(url.encode()).hexdigest()
        self.items = cached(key,elements_ok)
        if self.items is None:
            print("Downloading one site · api.openstreetmap.org",flush=True)
            try:
                reply = request(url)
            except (HTTPError,Split,InvalidReply,URLError) as exc:
                if isinstance(exc,Split) or getattr(exc,"code",None)==400:
                    raise ValueError("OSM map size limit. Select a smaller site.") from exc
                raise ValueError(f"OSM map · {exc}") from exc
            if not isinstance(reply,dict) or not elements_ok(reply.get("elements")):
                raise ValueError("OSM map · invalid response")
            self.items = reply["elements"]
            store_json(key,self.items)
        self.nodes = {item["id"]:item for item in self.items if item["type"]=="node"}

    def fetch(self,region,layer,box):
        # Use the same tag patterns as the selective Overpass requests.
        rule = FILTERS[layer]
        if layer=="Buildings":
            key,pattern = "building",None
        else:
            key,pattern = re.search(r'\["([^"]+)"[~=]"([^"]+)"',rule).groups()
        for item in self.items:
            if item["type"] not in ("node","way"):
                continue
            if layer!="Services" and not rule.startswith(item["type"]+"["):
                continue
            value = item.get("tags",{}).get(key,"")
            if layer=="Buildings":
                if not value or value=="no":
                    continue
            elif not re.fullmatch(pattern,value):
                continue
            if item["type"]=="node":
                yield item
                continue
            points = [self.nodes.get(ref) for ref in item["nodes"]]
            if not points or None in points:
                raise ValueError("OSM map · incomplete way geometry")
            if layer=="Services":
                center = {k:(min(p[k] for p in points)+max(p[k] for p in points))/2
                          for k in ("lon","lat")}
                yield dict(item,center=center)
            else:
                yield dict(item,geometry=points)


def feature(item,layer,region):
    point = item.get("center",item)
    if "lon" in point:
        geometry = dict(type="Point",coordinates=[point["lon"],point["lat"]])
    else:
        pts = [[p["lon"],p["lat"]] for p in item["geometry"]]
        if len(pts)<2:
            return
        if layer in ("Buildings","Water","Forests","Farmland"):
            if pts[0]!=pts[-1] or len(pts)<4:
                return
            geometry = dict(type="Polygon",coordinates=[pts])
        else:
            geometry = dict(type="LineString",coordinates=pts)
    g = ogr.CreateGeometryFromJson(json.dumps(geometry))
    if not g.IsValid():
        g = g.MakeValid()
    clipped = g.Intersection(region)
    if clipped.IsEmpty() or clipped.GetDimension()!=g.GetDimension():
        return
    return dict(type="Feature",geometry=json.loads(clipped.ExportToJson()),
                properties=dict(osm_id=str(item["id"]),osm_type=item["type"],
                                name=item.get("tags",{}).get("name",""),
                                tags=json.dumps(item.get("tags",{}),ensure_ascii=False)))


def create(spec):
    out = Path(spec["path"]).expanduser().resolve()
    if out.exists():
        raise ValueError(f"Package already exists. Choose a different name: {out}")
    if not out.parent.is_dir():
        raise ValueError(f"Folder not found: {out.parent}")
    region = (rectangle(spec["box"]) if "box" in spec else
              ogr.CreateGeometryFromJson(json.dumps(spec["geometry"])))
    if "box" in spec and "geometry" in spec:
        region = region.Intersection(ogr.CreateGeometryFromJson(json.dumps(spec["geometry"])))
    if not region or region.GetDimension()!=2 or region.IsEmpty() or not region.IsValid():
        raise ValueError("Invalid boundary")
    w,e,s,n = region.GetEnvelope()
    size = max((e-w)*111.32*math.cos(math.radians((s+n)/2)),(n-s)*111.132)
    if not (-180<=w<e<=180 and -89<=s<n<=89 and size<=277):
        raise ValueError("Check coordinates or reduce extent to 277 km")
    pbf=spec.get("pbf")
    for layer,limit in [] if pbf else [("Buildings",25),("Local streets",65)]:
        if layer in spec["layers"] and size>limit:
            raise ValueError(f"{layer}: select a smaller area (up to {limit} km)")
    cache = out.with_name(out.name+".cache")
    cache.mkdir(exist_ok=True)
    job = (SiteMap(cache,(w,s,e,n)) if not pbf and spec.get("site_map") and spec["layers"] else Download(cache))
    with tempfile.TemporaryDirectory(dir=out.parent) as tmp:
        tmp = Path(tmp)
        prepare_landscape(spec,(w,s,e,n),tmp)
        inputs = [tmp/"Orthophoto.tif"] if spec.get("imagery") else []
        def write(name,features):
            path = tmp/(name+".geojson")
            path.write_text(json.dumps(dict(type="FeatureCollection",name=name,
                features=features),ensure_ascii=False),encoding="utf8")
            inputs.append(path)
        write("Boundary",[dict(type="Feature",properties={"name":spec.get("name","Area")},
                               geometry=json.loads(region.Boundary().ExportToJson()))])
        empty = []
        if pbf:
            print("Reading local OSM extract",flush=True)
            files,empty=pbf_layers(pbf,region,spec["layers"],tmp)
            inputs.extend(files)
        for layer in [] if pbf else spec["layers"]:
            print(layer,flush=True)
            seen = set()
            rows = []
            for item in job.fetch(region,layer,(w,s,e,n)):
                key = item["type"],item["id"]
                if key in seen:
                    continue
                seen.add(key)
                row = feature(item,layer,region)
                if row:
                    rows.append(row)
                if len(seen)>100000:
                    raise ValueError(f"{layer}: over 100,000 objects. Reduce extent")
            if rows:
                write(layer,rows)
            else:
                empty.append(layer)
        if empty and len(empty)==len(spec["layers"]):
            raise ValueError(f"No OSM features in {', '.join(empty)}. Check the centre on OSM, enlarge the area or select Local streets. No package saved.")
        print("Building offline atlas",flush=True)
        root = tmp/"package"
        root.mkdir()
        build(root,inputs,None,osm_sources=True)
        if (tmp/"terrain.tif").exists():
            (tmp/"terrain.tif").rename(root/"terrain.tif")
            source=Path(spec["dem"]).name if spec.get("dem") else "Copernicus DEM GLO-30 · derived from Copernicus WorldDEM-30 © DLR e.V. 2010–2014 and © Airbus Defence and Space GmbH 2014–2018 provided under COPERNICUS by the European Union and ESA; all rights reserved"
            (root/"terrain.txt").write_text(source,encoding="utf8")
        (root/"region.geojson").write_text(region.ExportToJson())
        (root/"OSM.txt").write_text("© OpenStreetMap contributors · ODbL 1.0\nhttps://www.openstreetmap.org/copyright\n"+
            time.strftime("%Y-%m-%d")+"\n"+(Path(pbf).name if pbf else "OSM map" if spec.get("site_map") else "Overpass")+"\n"+str(spec["layers"])+"\nEmpty: "+str(empty),encoding="utf8")
        root.rename(out)
        return {"path":str(out),"empty":empty}


if __name__ == "__main__":
    try:
        spec = json.load(sys.stdin)
        print(json.dumps(search(spec["query"]) if "query" in spec else create(spec)))
    except Exception as error:
        sys.exit(str(error))
