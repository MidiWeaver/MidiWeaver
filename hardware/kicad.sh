#!/bin/sh
# Runs a command in the official image of KiCad, at the root of the repository:
#   hardware/kicad.sh python3 hardware/check.py
# The CI uses this version. The PDFs show it: check.py wants the same one.
set -eu
image=kicad/kicad:10.0.9@sha256:a76312572fee46b01e877c387935de542c5715d5c538ae7a6b3557663e92cc10
root=$(cd "$(dirname "$0")/.." && pwd)
# As the caller, so that new files are theirs, with a home where KiCad can write.
exec docker run --rm --network none --user "$(id -u):$(id -g)" \
  --volume "$root:/work" --workdir /work \
  --env HOME=/tmp/home --env PYTHONDONTWRITEBYTECODE=1 \
  "$image" sh -c 'mkdir -p "$HOME" && exec "$@"' sh "$@"
