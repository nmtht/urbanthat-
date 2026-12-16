import json
from pathlib import Path
import tempfile
from unittest.mock import patch
from urllib.parse import parse_qs

import osm


def check_invalid_json(tmp):
    from io import BytesIO

    def response(body):
        r = BytesIO(body)
        r.status = 200
        r.headers = {"Content-Type": "text/html" if body.startswith(b"<") else "application/json"}
        return r

    key = tmp / osm.hashlib.sha256(b"broken").hexdigest()
    key.write_bytes(b"")
    with patch.object(osm.time, "sleep"), patch.object(osm, "urlopen", side_effect=[
            response(b""), response(b"<html>Gateway error</html>"),
            response(b'{"elements":[]}')]) as send:
        job = osm.Download(tmp)
        assert job.get("broken") == []
        assert job.get("broken") == [] and send.call_count == 3
        assert send.call_args_list[0].args[0].host != send.call_args_list[1].args[0].host
        assert send.call_args.args[0].get_method() == "GET"
        assert json.loads(key.read_bytes()) == []

    with patch.object(osm.time, "sleep"), patch.object(osm, "urlopen", side_effect=[
            response(b'{"elements":'), response(b'{}'), response(b"<html><title>Proxy failure</title>")]):
        try:
            job.get("bad")
        except ValueError as exc:
            assert "Proxy failure" in str(exc) and "HTML/XML" in str(exc) and "HTTP 200" in str(exc)
        else:
            raise AssertionError("Invalid response was accepted")
        assert not (tmp / osm.hashlib.sha256(b"bad").hexdigest()).exists()

    with patch.object(osm.Path, "home", return_value=tmp), patch.object(osm.time, "sleep"), patch.object(
            osm, "urlopen", side_effect=[response(b" "), response(b"[]")]) as send:
        assert osm.search("test") == osm.search("test") == []
        assert send.call_count == 2


def check_site_map(tmp):
    spec = dict(path=str(tmp/"site.utproject"), box=[47.1815,53.1129,47.2415,53.1489],
                layers=["Places","Main roads","Local streets"],site_map=True)
    data = {"elements":[
        dict(type="node",id=1,lon=47.20,lat=53.13,tags={"place":"town","name":"Тест"}),
        dict(type="node",id=2,lon=47.21,lat=53.14),
        dict(type="node",id=3,lon=47.22,lat=53.13),
        dict(type="way",id=1,nodes=[1,2],tags={"highway":"primary"}),
        dict(type="way",id=2,nodes=[2,3],tags={"highway":"residential"}),
        dict(type="way",id=3,nodes=[1,2,3,1],tags={"building":"yes"})]}
    with patch.object(osm,"request",return_value=data) as req:
        result = osm.create(spec)
        assert not result["empty"]
        meta = json.loads((Path(result["path"])/"manifest.json").read_text())
        assert len(meta["layers"])==4 and len(meta["places"])==1
        assert req.call_count==1 and req.call_args.args[0].startswith("https://api.openstreetmap.org/")
        site = osm.SiteMap(tmp/"site.utproject.cache",spec["box"])
        assert [len(list(site.fetch(None,name,None))) for name in osm.FILTERS]==[0,0,0,1,1,0,0,1,1,0]
        assert req.call_count==1
        try:
            osm.SiteMap(tmp,[47,53,48,54])
        except ValueError as exc:
            assert "4.1" in str(exc)
        else:
            raise AssertionError("Oversized extract")
        assert req.call_count==1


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
    with patch.object(osm.Download, "fetch", return_value=[]):
        try:
            osm.create(spec)
        except ValueError as exc:
            assert "No OSM features" in str(exc)
        else:
            raise AssertionError("Unexpected empty package")
        assert not Path(spec["path"]).exists()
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
        check_invalid_json(Path(tmp))
        check_site_map(Path(tmp))
        check_gateway(Path(tmp))
        check(Path(tmp))
    print("OSM fixture verified")
