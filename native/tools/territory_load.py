"""Deterministic synthetic workload. Run in an empty directory."""
from pathlib import Path
import math
import json
import random

def generate(N):
    root = Path(f'Load{N}.utproject')
    root.mkdir()
    layers = []
    rng = random.Random(606)

    def pt(x, y):
        return [round(47 + x / 67000, 6), round(53 + y / 111132, 6)]

    def layer(name, typ, rows):
        with (root / f'vector-{len(layers)}.geojson').open('w') as f:
            f.write('{"type":"FeatureCollection","features":[')
            for i, (coords, attrs) in enumerate(rows):
                if i:
                    f.write(',')
                f.write(json.dumps(dict(type='Feature', properties=attrs, geometry=dict(type=typ, coordinates=coords)), separators=(',', ':')))
            f.write(']}')
        layers.append(dict(name=name, count=i + 1, tiles=[], bounds=[46.55, 47.45, 52.73, 53.27], raster=False))
    centers = [(6000 * x, 6000 * y) for x in range(-4, 5) for y in range(-4, 5)]
    centers.sort(key=lambda t: math.hypot(*t))
    layer('Places', 'Point', ((pt(x, y), dict(name=f'Sector {i + 1:02}', place='town')) for i, (x, y) in enumerate(centers)))
    layer('Main roads', 'LineString', (([pt(-29000, k), pt(29000, k)] if j else [pt(k, -29000), pt(k, 29000)], dict(highway='primary')) for k in range(-24000, 24001, 6000) for j in range(2)))
    layer('Rivers', 'LineString', [([pt(600 + math.sin(y / 1600) * 450, y) for y in range(-29000, 29001, 200)], {})])

    def roads():
        for i in range(N // 50):
            x, y = centers[i % 81]
            j = i // 81
            k = (j // 2 + 1) // 2 * (-1 if j % 4 >= 2 else 1) * 200
            yield ([pt(x + k, y - 2600), pt(x + k, y + 2600)] if j % 2 else [pt(x - 2600, y + k), pt(x + 2600, y + k)], {})
    layer('Local streets', 'LineString', roads())

    def houses(lo, hi):
        for i in range(lo, hi):
            a, b = centers[i % 81]
            j = i // 81

            def offset(k):
                return (k // 2 + 1) * (-1 if k % 2 else 1)
            r = math.isqrt(j)
            u, v = (j - r * r, r) if j - r * r <= r else (r, j - r * r - r - 1)
            x = a + offset(u) * 40 - 10
            y = b + offset(v) * 40 - 10
            if abs(x - 600 - 450 * math.sin(y / 1600)) < 35:
                x += 80
            w = rng.randrange(12, 26)
            h = rng.randrange(12, 26)
            yield ([[pt(x, y), pt(x + w, y), pt(x + w, y + h), pt(x, y + h), pt(x, y)]], {})
    count = N - N // 50 - 100
    for lo in range(0, count, 100000):
        layer(f'Buildings {lo // 100000 + 1}', 'Polygon', houses(lo, min(lo + 100000, count)))
    assert sum((l['count'] for l in layers)) == N
    (root / 'manifest.json').write_text(json.dumps(dict(version=1, origin=[53, 47], size=60000, layers=layers, places=[], scales_km=[60, 10, 2])))
    print(N, flush=True)


if __name__ == "__main__":
    for count in (10_000, 100_000, 1_000_000):
        generate(count)
