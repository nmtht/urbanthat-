import json
from pathlib import Path
import tempfile
from unittest.mock import patch
from urllib.parse import parse_qs

import osm


def check_gateway(tmp):
    def error(code):
        return osm.HTTPError("https://example.invalid",code,"Unavailable",{},None)

    # A gateway failure should affect only the current fragment.
    ok = {"elements":[]}
    with patch.object(osm.time,"sleep"), patch.object(osm,"request",
            side_effect=[error(502),ok,ok,error(502),error(502),ok]) as send:
        job = osm.Download(tmp)
        job.get("one")
        job.get("two")
        job.get("one")
        assert send.call_count==3
        assert osm.SERVERS[0] in send.call_args_list[0].args[0]
        assert osm.SERVERS[1] in send.call_args_list[1].args[0]
        assert send.call_args_list[1].args[0]==send.call_args_list[2].args[0]
        job.get("three")
        assert send.call_count==6 and "?data=three" in send.call_args.args[0]
    for code in (429,502):
        with patch.object(osm.time,"sleep"), patch.object(osm,"request",side_effect=error(code)) as send:
            try:
                osm.Download(tmp).get("unavailable")
            except ValueError as exc:
                assert str(code) in str(exc) and "cached" in str(exc)
            else:
                raise AssertionError("Gateway error was swallowed")
            assert send.call_count==3
            if code==429:
                assert all(osm.SERVERS[0] in c.args[0] for c in send.call_args_list)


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
        check_gateway(Path(tmp))
        check(Path(tmp))
    print("OSM fixture verified")
