"""Synthetic fixture only. Pass a new folder to keep the result for manual QA."""
from pathlib import Path
import tempfile
import sys
import json
from territory import build, gdal, ogr, osr, np


def check(folder):
    root = folder / 'demo.utproject'
    root.mkdir()
    points = folder / "Places.csv"
    points.write_text("name,lon,lat,population\nЛесное,47,53,400\nОзёрное,47.3,53.1,100\nЦентр,47.14,53.06,5000\n", encoding="utf8")
    area = folder / "Boundary.geojson"
    area.write_text(json.dumps(dict(type="Polygon", coordinates=[
        [[46.93,53],[47.1,52.95],[47.37,53],[47.32,53.15],[47.09,53.16],[46.93,53]],
        [[47.11,53.01],[47.11,53.04],[47.18,53.04],[47.18,53.01],[47.11,53.01]]])))
    road = folder / "network.gpkg"
    db = ogr.GetDriverByName("GPKG").CreateDataSource(str(road))
    merc = osr.SpatialReference()
    merc.ImportFromEPSG(3857)
    geo = osr.SpatialReference()
    geo.ImportFromEPSG(4326)
    geo.SetAxisMappingStrategy(osr.OAMS_TRADITIONAL_GIS_ORDER)
    line = ogr.CreateGeometryFromWkt("LINESTRING(47 53,47.14 53.06,47.3 53.1)")
    line.Transform(osr.CoordinateTransformation(geo,merc))
    layer = db.CreateLayer("Road",merc,ogr.wkbLineString)
    f = ogr.Feature(layer.GetLayerDefn())
    f.SetGeometry(line)
    layer.CreateFeature(f)
    db = None
    tif = folder / "Relief.tif"
    ds = gdal.GetDriverByName("GTiff").Create(str(tif),100,60,1,gdal.GDT_Float32)
    ds.SetProjection(geo.ExportToWkt())
    ds.SetGeoTransform([46.9,.005,0,53.2,0,-.005])
    y,x = np.indices((60,100))
    ds.GetRasterBand(1).WriteArray(np.sin(x/12)+np.cos(y/7))
    ds = None
    build(root,[tif,area,road,points],"EPSG:4326")
    meta = json.loads((root/"manifest.json").read_text())
    assert meta["places"][0]["attrs"]["name"] == "Лесное"
    assert all(l["tiles"] for l in meta["layers"])
    def vector(idx):
        return json.loads((root/f"vector-{idx}.geojson").read_text())["features"]
    assert abs(vector(2)[0]["geometry"]["coordinates"][1][0]-47.14)<1e-8
    assert len(vector(1)[0]["geometry"]["coordinates"])==2
    assert vector(3)[0]["properties"]["name"]=="Лесное"
    db = ogr.Open(str(root/"data.gpkg"))
    assert db.GetLayerByName("layer_3").GetNextFeature()["population"] == "400"
    f = db.GetLayerByName("layer_2").GetNextFeature()
    assert abs(f.geometry().GetX(1)-47.14)<1e-8
    f = db.GetLayerByName("layer_1").GetNextFeature()
    assert f.geometry().GetGeometryCount()==2
    mask = gdal.Open(str(root/"1-1-0-0.png")).ReadAsArray()[3]
    assert mask[298,256]==0 and mask[256,256]==255
    assert all((root/f"1-4-{i}-1.png").exists() for i in [1,2])
    print("Verified",root)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        check(Path(sys.argv[1] if len(sys.argv)>1 else tmp))
