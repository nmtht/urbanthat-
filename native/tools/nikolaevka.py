"""Build a separate OSM benchmark package centred on Nikolaevka."""
import argparse
import json
import math
from pathlib import Path

from osm import create


def build_sample(km, path, pbf=None):
    demo = Path(__file__).resolve().parents[2] / "examples/Nikolaevka.utproject"
    lat, lon = json.loads((demo / "manifest.json").read_text())["origin"]
    dx = km / (2 * 111.32 * math.cos(math.radians(lat)))
    dy = km / (2 * 111.132)
    layers = ["Places", "Main roads", "Rail", "Water", "Rivers", "Forests", "Services"]
    if km <= 10:
        layers += ["Local streets", "Buildings"]
    result = create(dict(path=path, name=f"Nikolaevka {km} km",
                         box=[lon-dx, lat-dy, lon+dx, lat+dy],
                         layers=layers, site_map=km == 2, pbf=pbf))
    manifest = Path(result["path"]) / "manifest.json"
    data = json.loads(manifest.read_text())
    data["scales_km"] = [s for s in (60, 10, 2) if s <= km]
    manifest.write_text(json.dumps(data, ensure_ascii=False))
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("km", type=int, choices=[2, 10, 60])
    parser.add_argument("path")
    parser.add_argument("--pbf", help="Local regional .osm.pbf instead of network")
    args = parser.parse_args()
    print(build_sample(args.km, args.path, args.pbf))
