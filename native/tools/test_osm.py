import json
from pathlib import Path
import tempfile
from unittest.mock import patch
from urllib.parse import parse_qs

import osm


def check(tmp):
    spec = dict(path=str(tmp/"demo.utproject"),box=[47.,53.,47.2,53.1],
                layers=["Places","Main roads"])
    queries = []
    def reply(url, body):
        q = parse_qs(body.decode())["data"][0]
        queries.append(q)
        assert "building" not in q and "residential" not in q
        if "highway" in q:
            return dict(elements=[dict(type="way",id=4,geometry=[
                dict(lon=46.,lat=53.05),dict(lon=48.,lat=53.05)])])
        if len(queries)==1:
            return dict(remark="timeout",elements=[dict(type="node",id=0)])
        return dict(elements=[dict(type="node",id=3,lon=47.1,lat=53.05,
                                   tags=dict(name="Тест"))])
    with patch.object(osm,"request",reply),patch.object(osm.time,"sleep"):
        result = osm.create(spec)
        assert len(queries)==4
        root = Path(result["path"])
        meta = json.loads((root/"manifest.json").read_text())
        assert len(meta["places"])==1 and meta["places"][0]["name"]=="Тест"
        assert meta["layers"][2]["bounds"][:2]==[47.,47.2]
        job = osm.Download(tmp/"demo.utproject.cache")
        assert job.get(queries[1])[0]["id"]==3 and len(queries)==4
        try:
            osm.create(dict(spec,path=str(tmp/"large"),box=[47.,53.,48.,54.],layers=["Buildings"]))
        except ValueError as exc:
            assert "Buildings" in str(exc)
        else:
            raise AssertionError("Building extent limit")
        assert len(queries)==4


if __name__=="__main__":
    with tempfile.TemporaryDirectory() as tmp:
        check(Path(tmp))
    print("OSM fixture verified")
