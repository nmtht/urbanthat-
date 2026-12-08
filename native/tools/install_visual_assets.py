#!/usr/bin/env python3
"""Download external visual assets into native/assets. No Python packages needed."""
import argparse
import hashlib
import json
import pathlib
import shutil
import subprocess
import sys
import urllib.parse
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parents[1] / "assets"
MATERIALS = [
    "asphalt_02", "concrete_pavement_02", "leafy_grass", "red_bricks_04",
    "sandstone_blocks_04", "plastered_wall_05", "dirty_concrete", "brick_pavement",
    "brown_brick_02", "white_bricks", "cobblestone_floor_001", "painted_concrete_02",
]
HEADERS = {"User-Agent": "UrbanThatNative/0.3 (https://github.com/nmtht/urbanthat-)"}

def request(url):
    return urllib.request.urlopen(urllib.request.Request(url, headers=HEADERS), timeout=90)

def files(slug):
    with request("https://api.polyhaven.com/files/" + urllib.parse.quote(slug)) as r:
        return json.load(r)

def download(meta, path):
    if isinstance(meta, str):
        meta = {"url": meta}
    expected = meta.get("md5") or meta.get("hash")
    if expected and len(expected) != 32:
        expected = None
    if path.exists() and path.stat().st_size:
        if expected and hashlib.md5(path.read_bytes()).hexdigest() == expected:
            return
        if not expected and path.stat().st_size == meta.get("size"):
            return
    path.parent.mkdir(parents=True, exist_ok=True)
    temp = path.with_suffix(path.suffix + ".part")
    try:
        with request(meta["url"]) as response, temp.open("wb") as out:
            shutil.copyfileobj(response, out)
        if expected and hashlib.md5(temp.read_bytes()).hexdigest() != expected:
            raise RuntimeError("checksum mismatch: " + str(path))
        if meta.get("size") and temp.stat().st_size != meta["size"]:
            raise RuntimeError("size mismatch: " + str(path))
        temp.replace(path)
        print("Installed", path.relative_to(ROOT))
    finally:
        if temp.exists():
            temp.unlink()

def install_material(slug, resolutions):
    data = files(slug)
    for res in resolutions:
        for kind in ("diff", "nor_gl", "arm"):
            variants = data.get(kind, {}).get(res, {})
            meta = variants.get("jpg") or variants.get("png")
            if not meta:
                raise RuntimeError(f"{slug}: missing {kind}/{res}")
            ext = "jpg" if "jpg" in variants else "png"
            download(meta, ROOT / "materials" / slug / res / (kind + "." + ext))

def install_hdri():
    # Bevy 0.15's example prefiltered environment cubemaps. Source: HDRIHaven (CC0),
    # credited in Bevy's CREDITS.md. These are lighting probes, not a sky panorama.
    base = "https://raw.githubusercontent.com/bevyengine/bevy/v0.15.3/assets/environment_maps/"
    for name in ("pisa_diffuse_rgb9e5_zstd.ktx2", "pisa_specular_rgb9e5_zstd.ktx2"):
        path = ROOT / "environment" / name
        if not path.exists():
            download(base + name, path)
        if path.read_bytes()[:12] != b"\xabKTX 20\xbb\r\n\x1a\n":
            path.unlink(missing_ok=True)
            raise RuntimeError("HDRI file was not a KTX2 binary")

def find_url_nodes(data):
    if isinstance(data, dict):
        if isinstance(data.get("url"), str):
            yield data
        for value in data.values():
            if isinstance(value, (dict, list)):
                yield from find_url_nodes(value)
    elif isinstance(data, list):
        for value in data:
            yield from find_url_nodes(value)

def install_tree(slug, target, blender):
    # Source model is optional and may be millions of polygons. Never install
    # a full-resolution scan directly into an interactive city scene.
    data = files(slug)
    nodes = list(find_url_nodes(data.get("gltf", {}).get("1k", {})))
    primary = next((n for n in nodes if urllib.parse.urlparse(n["url"]).path.endswith(".gltf")), None)
    if primary is None:
        raise RuntimeError("No 1K glTF model found for " + slug)
    staging = ROOT / "source_models" / slug
    staging.mkdir(parents=True, exist_ok=True)
    src = staging / "model.gltf"
    download(primary, src)
    manifest = json.loads(src.read_text())
    for item in manifest.get("buffers", []) + manifest.get("images", []):
        uri = item.get("uri", "")
        if not uri or uri.startswith("data:"):
            continue
        rel = pathlib.PurePosixPath(urllib.parse.unquote(uri))
        if rel.is_absolute() or ".." in rel.parts:
            raise RuntimeError("Unsafe glTF asset path")
        meta = next((n for n in nodes if urllib.parse.unquote(urllib.parse.urlparse(n["url"]).path).endswith("/" + rel.name)), None)
        if meta is None:
            raise RuntimeError("Missing glTF dependency: " + uri)
        download(meta, staging / pathlib.Path(*rel.parts))
    output = ROOT / "trees" / target
    output.parent.mkdir(parents=True, exist_ok=True)
    script = pathlib.Path(__file__).with_name("prepare_tree.py")
    subprocess.run([blender, "--background", "--python", str(script), "--", str(src), str(output)], check=True)
    if not output.is_file():
        raise RuntimeError("Blender did not produce the tree GLB")

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--high", action="store_true", help="also install 2K textures")
    parser.add_argument("--trees", action="store_true", help="download and optimize real tree models using Blender")
    parser.add_argument("--blender", default=shutil.which("blender") or "/Applications/Blender.app/Contents/MacOS/Blender")
    args = parser.parse_args()
    failures = []
    for slug in MATERIALS:
        try:
            install_material(slug, ["1k", "2k"] if args.high else ["1k"])
        except Exception as e:
            failures.append(f"{slug}: {e}")
    try:
        install_hdri()
    except Exception as e:
        failures.append(f"HDRI: {e}")
    if args.trees:
        for slug, target in [("tree_small_02", "tree.glb"), ("fir_tree_01", "fir.glb")]:
            try:
                install_tree(slug, target, args.blender)
            except Exception as e:
                failures.append(f"{slug}: {e}")
    print("Materials and tree source: https://polyhaven.com/ (CC0; Powered by Poly Haven).")
    print("HDR environment: Bevy v0.15.3 example assets; see Bevy CREDITS.md.")
    if failures:
        print("Some assets could not be installed; available assets will still work:", file=sys.stderr)
        for error in failures:
            print(" -", error, file=sys.stderr)
        return 1
    print("Done. Restart Urban That.")
    return 0

if __name__ == "__main__":
    sys.exit(main())
