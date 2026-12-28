"""Build an offline municipal atlas. Requires Python GDAL and NumPy."""
import argparse
import csv as csv_module
import json
import math
from pathlib import Path
import shutil
import tempfile

import numpy as np
from osgeo import gdal, ogr, osr

gdal.UseExceptions()
ogr.UseExceptions()
gdal.SetCacheMax(128 << 20)


def build(root, paths, fallback, *, osm_sources=False):
    layers, places, sources = [], [], []
    db = ogr.GetDriverByName("GPKG").CreateDataSource(str(root / "data.gpkg"))
    geo = osr.SpatialReference()
    geo.ImportFromEPSG(4326)
    geo.SetAxisMappingStrategy(osr.OAMS_TRADITIONAL_GIS_ORDER)
    for i, path in enumerate(paths):
        folder = root / "sources" / str(i)
        folder.mkdir(parents=True)
        src = shutil.copy2(path, folder)
        if path.suffix.lower() in (".tif", ".tiff"):
            ds = gdal.Open(str(src))
            crs = ds.GetProjection() or fallback
            if not crs:
                raise ValueError(f"{path}: задайте --crs")
            vrt = gdal.Warp("", ds, format="VRT", srcSRS=crs, dstSRS="EPSG:4326")
            x, dx, _, y, _, dy = vrt.GetGeoTransform()
            bounds = [x, x+dx*vrt.RasterXSize, y+dy*vrt.RasterYSize, y]
            sources.append((ds, crs))
            layers.append(dict(source=str(Path(src).relative_to(root)),name=path.stem, bounds=bounds, raster=True, count=1, crs=crs))
            continue
        csv = path.suffix.lower() == ".csv"
        opts = ["X_POSSIBLE_NAMES=lon,longitude,x", "Y_POSSIBLE_NAMES=lat,latitude,y"] if csv else []
        ds = gdal.OpenEx(str(src), gdal.OF_VECTOR, open_options=opts)
        for layer in ds:
            ref = layer.GetSpatialRef()
            if not ref:
                if not fallback:
                    raise ValueError(f"{path}: задайте --crs, например EPSG:4326 для долготы и широты")
                ref = osr.SpatialReference()
                ref.SetFromUserInput(fallback)
            ref.SetAxisMappingStrategy(osr.OAMS_TRADITIONAL_GIS_ORDER)
            transform = osr.CoordinateTransformation(ref, geo)
            idx = len(layers)
            out = db.CreateLayer(f"layer_{idx}", geo, ogr.wkbUnknown, options=["SPATIAL_INDEX=YES","FID=ut_id","GEOMETRY_NAME=ut_geom"])
            for field in layer.schema:
                out.CreateField(field)
            out.StartTransaction()
            for f in layer:
                g = f.GetGeometryRef()
                if not g or g.IsEmpty() or not g.IsValid() or g.Transform(transform) != 0:
                    raise ValueError(f"{path}: ошибка геометрии у FID {f.GetFID()}")
                row = ogr.Feature(out.GetLayerDefn())
                row.SetFrom(f)
                row.SetFID(-1)
                out.CreateFeature(row)
                if g.GetGeometryName() == "POINT":
                    attrs = {k: str(v) for k,v in f.items().items()}
                    name = next((v for k,v in attrs.items() if k.lower() in ("name","название","name:ru","title")), None)
                    if name:
                        places.append(dict(layer=idx,name=name,attrs=attrs,xy=[g.GetX(),g.GetY()]))
            out.CommitTransaction()
            if not out.GetFeatureCount():
                raise ValueError(f"{path}: пустой слой {layer.GetName()}")
            # Portable WGS84 geometry for the native renderer. OSM packages
            # already carry normalized GeoJSON, so avoid duplicating them.
            if not osm_sources:
                out.ResetReading()
                with (root/f"vector-{idx}.geojson").open("w",encoding="utf8") as stream:
                    stream.write('{"type":"FeatureCollection","features":[')
                    for j,feature in enumerate(out):
                        if j:
                            stream.write(',')
                        stream.write(feature.ExportToJson())
                    stream.write(']}')
            sources.append((out, None))
            layers.append(dict(source=str(Path(src).relative_to(root)),name=layer.GetName(),bounds=out.GetExtent(),raster=False,
                               count=out.GetFeatureCount(),crs=ref.ExportToWkt()))
    if not layers:
        raise ValueError("Нет пространственных слоёв")
    west,east,south,north = [op(l["bounds"][i] for l in layers) for i,op in enumerate((min,max,min,max))]
    if not (-180 <= west <= east <= 180 and -89 <= south <= north <= 89):
        raise ValueError("Проверьте систему координат и порядок осей")
    lat,lon = (north+south)/2,(east+west)/2
    mx,my = 111320*math.cos(math.radians(lat)),111132
    size = max(1000,(east-west)*mx,(north-south)*my)*1.08
    if size > 300000:
        raise ValueError("Размер больше 300 км. Проверьте систему координат или разделите проект")
    bounds = [lon-size/2/mx,lat-size/2/my,lon+size/2/mx,lat+size/2/my]
    png = gdal.GetDriverByName("PNG")
    mem = gdal.GetDriverByName("MEM")
    for idx,(data,crs) in enumerate(sources):
        tiles = []
        for n in (1,4,16):
            width = 512*n
            if crs:
                ds = gdal.Warp("",data,format="VRT",srcSRS=crs,dstSRS="EPSG:4326",
                               outputBounds=bounds,width=width,height=width,dstAlpha=True)
                stretch = None
                if data.GetRasterBand(1).DataType != gdal.GDT_Byte:
                    stretch = data.GetRasterBand(1).ComputeRasterMinMax(False)
            else:
                ds = mem.Create("",width,width,1)
                ds.SetProjection(geo.ExportToWkt())
                ds.SetGeoTransform([bounds[0],size/mx/width,0,bounds[3],0,-size/my/width])
                data.ResetReading()
                gdal.RasterizeLayer(ds,[1],data,burn_values=[255],options=["ALL_TOUCHED=TRUE"])
            for y in range(n):
                for x in range(n):
                    a = ds.ReadAsArray(x*512,y*512,512,512)
                    if crs:
                        if not a[-1].any():
                            continue
                        rgb = a[:3] if len(a)>=4 else np.repeat(a[:1],3,axis=0)
                        if stretch:
                            lo,hi = stretch
                            rgb = (rgb.astype(float)-lo)*255/max(hi-lo,1e-9)
                        rgba = [*rgb,np.where(a[-1]>0,255,0)]
                    else:
                        if not a.any():
                            continue
                        white = np.full_like(a,255)
                        rgba = [white,white,white,a]
                    tile = mem.Create("",512,512,4)
                    for b,band in enumerate(rgba):
                        tile.GetRasterBand(b+1).WriteArray(np.clip(band,0,255).astype('uint8'))
                    key = f"{idx}-{n}-{x}-{y}"
                    png.CreateCopy(str(root / (key+".png")),tile)
                    tiles.append(key)
            ds = None
        layers[idx]["tiles"] = tiles
    with (root/"inventory.csv").open("w",encoding="utf-8-sig",newline="") as stream:
        writer = csv_module.writer(stream)
        writer.writerow(["Файл","Слой","Записи","CRS","Владелец","Дата данных","Лицензия","Точность","Пропуски"])
        for layer in layers:
            writer.writerow([layer[k] for k in ("source","name","count","crs")]+[""]*5)
    (root/"manifest.json").write_text(json.dumps(dict(version=1,origin=[lat,lon],size=size,
        layers=layers,places=places),ensure_ascii=False,allow_nan=False),encoding="utf8")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("output",type=Path)
    p.add_argument("inputs",nargs="+",type=Path)
    p.add_argument("--crs", help="Fallback for sources without CRS")
    args = p.parse_args()
    if args.output.exists():
        p.error("Choose a new package path")
    with tempfile.TemporaryDirectory(dir=args.output.parent) as tmp:
        root = Path(tmp)/"atlas"
        root.mkdir()
        build(root,args.inputs,args.crs)
        root.rename(args.output)
