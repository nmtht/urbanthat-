"""District imports. The native worker embeds this file alongside osm.py."""
import json
import math
from pathlib import Path
import re
from osgeo import gdal, ogr
import numpy as np


def local_source(value):
    path = Path(value).expanduser().resolve()
    if not path.is_file():
        raise ValueError(f"Файл не найден: {path}")
    return str(path)


def pbf_layers(filename, region, requested, folder):
    """Read the regional file once. Keep the node index in GDAL and stream the clipped output."""
    from contextlib import ExitStack
    source = local_source(filename)
    ds = gdal.OpenEx(source, gdal.OF_VECTOR, allowed_drivers=["OSM"])
    if ds is None:
        raise ValueError("GDAL не удалось открыть выгрузку OSM")
    w,e,s,n = region.GetEnvelope()
    counts = dict.fromkeys(requested,0)
    paths = {k:folder/(k+".geojson") for k in requested}
    with ExitStack() as stack:
        streams = {k:stack.enter_context(path.open("w",encoding="utf8")) for k,path in paths.items()}
        for name, stream in streams.items():
            stream.write('{"type":"FeatureCollection","name":'+json.dumps(name)+',"features":[')
        scanned = 0
        while True:
            f, layer = ds.GetNextFeature()
            if f is None:
                break
            scanned += 1
            if scanned % 50000==0:
                print(f"OSM · прочитано записей — {scanned:,}",flush=True)
            g=f.GetGeometryRef()
            if not g or g.IsEmpty():
                continue
            left,right,bottom,top=g.GetEnvelope()
            if right<w or left>e or bottom>n or top<s:
                continue
            tags={k:str(v) for k,v in f.items().items() if v is not None}
            tags.update(re.findall(r'"([^"]+)"=>"([^"]*)"',tags.pop("other_tags","")))
            dim=g.GetDimension()
            names=[]
            if dim==0 and tags.get("place") in ("city","town","village","hamlet","isolated_dwelling"):
                names.append("Places")
            if dim==1:
                h=tags.get("highway","")
                if h.removesuffix("_link") in ("motorway","trunk","primary","secondary","tertiary"):
                    names.append("Main roads")
                if h in ("residential","living_street","service","unclassified"):
                    names.append("Local streets")
                if tags.get("railway")=="rail":
                    names.append("Rail")
                if tags.get("waterway") in ("river","stream","canal"):
                    names.append("Rivers")
            if dim==2:
                if tags.get("building","no")!="no":
                    names.append("Buildings")
                land=tags.get("landuse")
                if land=="forest" or tags.get("natural")=="wood":
                    names.append("Forests")
                if land=="reservoir" or tags.get("natural")=="water":
                    names.append("Water")
                if land in ("farmland","farmyard","meadow","orchard","vineyard"):
                    names.append("Farmland")
            if tags.get("amenity") in ("hospital","clinic","school","kindergarten","college","university","library","community_centre"):
                names.append("Services")
            for name in names:
                if name not in streams:
                    continue
                shape=g.PointOnSurface() if name=="Services" and dim==2 else g
                if not shape.IsValid():
                    shape=shape.MakeValid()
                part=shape.Intersection(region)
                if part.IsEmpty() or part.GetDimension()!=shape.GetDimension():
                    continue
                props=dict(osm_id=tags.get("osm_id",tags.get("osm_way_id",str(f.GetFID()))),
                           name=tags.get("name:ru",tags.get("name","")),tags=json.dumps(tags,ensure_ascii=False))
                stream=streams[name]
                if counts[name]:
                    stream.write(",")
                stream.write('{"type":"Feature","properties":'+json.dumps(props,ensure_ascii=False)+
                             ',"geometry":'+part.ExportToJson()+'}')
                counts[name]+=1
        for stream in streams.values():
            stream.write(']}')
    return [paths[k] for k in requested if counts[k]], [k for k in requested if not counts[k]]


def prepare_landscape(spec, box, tmp):
    w,s,e,n=box
    imagery=spec.get("imagery")
    if imagery:
        print("Обрезка ортофотоплана",flush=True)
        dst=tmp/"Orthophoto.tif"
        image=gdal.Open(local_source(imagery))
        if image.RasterCount not in (1,3,4) or not image.GetProjection():
            raise ValueError("Нужен ортофотоплан с геопривязкой в оттенках серого, RGB или RGBA")
        gdal.Warp(str(dst),image,dstSRS="EPSG:4326",outputBounds=box,
                  width=min(image.RasterXSize,4096),height=min(image.RasterYSize,4096),
                  resampleAlg="bilinear",dstAlpha=True,creationOptions=["COMPRESS=DEFLATE"])
    dem=spec.get("dem")
    if not dem and not spec.get("copernicus"):
        return
    print("Подготовка рельефа · 257 × 257",flush=True)
    if dem:
        paths=[local_source(dem)]
    else:
        paths=[]
        for lat in range(math.floor(s),math.ceil(n)):
            for lon in range(math.floor(w),math.ceil(e)):
                tile=f"Copernicus_DSM_COG_10_{'N' if lat>=0 else 'S'}{abs(lat):02d}_00_{'E' if lon>=0 else 'W'}{abs(lon):03d}_00_DEM"
                paths.append(f"/vsicurl/https://copernicus-dem-30m.s3.amazonaws.com/{tile}/{tile}.tif")
        if len(paths)>16:
            raise ValueError("Для более чем 16 тайлов Copernicus нужна локальная модель высот")
    with gdal.config_options({"GDAL_DISABLE_READDIR_ON_OPEN":"EMPTY_DIR","GDAL_HTTP_TIMEOUT":"35","GDAL_HTTP_CONNECTTIMEOUT":"10"}):
        for path in paths:
            src=gdal.Open(path)
            if src.RasterCount!=1 or not src.GetProjection():
                raise ValueError("Нужен одноканальный GeoTIFF высот в метрах с системой координат")
        dx,dy=(e-w)/512,(n-s)/512
        ds=gdal.Warp(str(tmp/"terrain.tif"),paths,dstSRS="EPSG:4326",
                     outputBounds=[w-dx,s-dy,e+dx,n+dy],width=257,height=257,
                     outputType=gdal.GDT_Float32,dstNodata=-9999,resampleAlg="bilinear")
        a=ds.ReadAsArray()
        if not (np.isfinite(a)&(a!=-9999)).any():
            raise ValueError("Модель высот не покрывает территорию")
