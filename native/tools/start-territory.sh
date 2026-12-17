#!/usr/bin/env bash
# Run from any directory. Reuse an existing GIS environment if possible.
set -euo pipefail
native_dir="$(cd "$(dirname "$0")/.." && pwd)"
job=editor
if [[ "${1:-}" == --nikolaevka ]]; then
    job=nikolaevka
    shift
else
    cd "$native_dir"
fi
prefix="$HOME/.urbanthat/urban-gis"
check_python() {
    "$1" -c 'import numpy; from osgeo import ogr, gdal, osr' >/dev/null 2>&1
}
launch() {
    export URBANTHAT_PYTHON="$1"
    echo "GIS Python: $URBANTHAT_PYTHON"
    shift
    if [[ "$job" == nikolaevka ]]; then
        exec "$URBANTHAT_PYTHON" "$native_dir/tools/nikolaevka.py" "$@"
    fi
    exec cargo run --locked
}
for candidate in "${URBANTHAT_PYTHON:-}" "$prefix/bin/python" python3 "$HOME"/{miniforge3,miniconda3,anaconda3,.conda}/envs/urban-gis/bin/python /opt/{anaconda3,homebrew/Caskroom/miniforge/base}/envs/urban-gis/bin/python /opt/homebrew/bin/python3 /usr/local/bin/python3 /usr/bin/python3; do
    if [[ -n "$candidate" ]] && check_python "$candidate"; then
        launch "$(command -v "$candidate")" "$@"
    fi
done

manager="$(command -v conda || true)"
for c in "${CONDA_EXE:-}" "$HOME"/{miniforge3,miniconda3,anaconda3}/bin/conda /opt/anaconda3/bin/conda /opt/homebrew/bin/conda /usr/local/bin/conda; do
    if [[ -x "$c" ]]; then manager="$c"; break; fi
done
if [[ -z "$manager" ]]; then
    if ! command -v brew >/dev/null; then
        echo 'Install Miniforge from https://github.com/conda-forge/miniforge/releases and run this command again.' >&2
        exit 1
    fi
    brew install --cask miniforge
    manager="$(brew --prefix)/bin/conda"
fi
mkdir -p "$HOME/.urbanthat"
action=create
if [[ -d "$prefix/conda-meta" ]]; then
    action=install
elif [[ -e "$prefix" ]]; then
    echo "Existing folder is not a conda environment: $prefix" >&2
    exit 1
fi
"$manager" "$action" --prefix "$prefix" --override-channels -c conda-forge python=3.12 gdal numpy -y
"$prefix/bin/python" -c 'import numpy; from osgeo import ogr, gdal, osr'
launch "$prefix/bin/python" "$@"
