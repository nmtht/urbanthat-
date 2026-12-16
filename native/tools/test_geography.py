"""Offline municipal workflow. Optional CLI argument is an equivalent binary PBF fixture."""
import json
from pathlib import Path
import tempfile
import sys
from unittest.mock import patch
from osgeo import osr, gdal
import numpy as np
from osm import create

XML = """<osm version="0.6" generator="test">
<node id="1" lat="53.01" lon="47.01"><tag k="name" v="Центр"/><tag k="place" v="town"/></node>
<node id="2" lat="53.02" lon="47.01"/>
<node id="3" lat="53.02" lon="47.02"/>
<node id="4" lat="53.03" lon="47.07"/>
<node id="5" lat="54" lon="47.01"><tag k="name" v="Outside"/><tag k="place" v="town"/></node>
<way id="1"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="1"/><tag k="landuse" v="forest"/></way>
<way id="2"><nd ref="1"/><nd ref="4"/><tag k="highway" v="primary"/></way>
</osm>"""


def check(folder,source=None):
    if not source:
        source=folder/"region.osm"
        source.write_text(XML,encoding="utf8")
    epsg=osr.SpatialReference()
    epsg.ImportFromEPSG(4326)
    dem=folder/"local.tif"
    ds=gdal.GetDriverByName("GTiff").Create(str(dem),80,80,1,gdal.GDT_Float32)
    ds.SetProjection(epsg.ExportToWkt())
    ds.SetGeoTransform([47,.001,0,53.08,0,-.001])
    y,x=np.indices((80,80))
    ds.GetRasterBand(1).WriteArray(200+50*np.sin(x/12)+20*np.cos(y/7))
    ds=None
    root=folder/"region.utproject"
    with patch("osm.request",side_effect=AssertionError("unexpected network call")):
        result=create(dict(box=[47.,53.,47.05,53.05],path=str(root),pbf=str(source),
                           layers=["Forests","Main roads","Places"],dem=str(dem),imagery=str(dem)))
    assert not result["empty"]
    meta=json.loads((root/"manifest.json").read_text())
    assert len(meta["places"])==1 and meta["places"][0]["name"]=="Центр"
    assert meta["layers"][0]["raster"]
    assert meta["layers"][3]["bounds"][1]<=47.050001
    grid=gdal.Open(str(root/"terrain.tif"))
    assert grid.RasterXSize==257 and grid.RasterYSize==257
    print("Verified",root)


if __name__=="__main__":
    with tempfile.TemporaryDirectory() as tmp:
        check(Path(tmp) if len(sys.argv)<2 else Path(sys.argv[1]),sys.argv[2] if len(sys.argv)>2 else None)
