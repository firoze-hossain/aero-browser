#!/usr/bin/env bash
set -euo pipefail

OUT="${1:-target/aero-sbom.cdx.json}"
mkdir -p "$(dirname "$OUT")"
TMP_META="$(mktemp)"
trap 'rm -f "$TMP_META"' EXIT

cargo metadata --format-version 1 > "$TMP_META"
python3 - "$TMP_META" "$OUT" <<'PYEOF'
import json, sys, uuid
with open(sys.argv[1], "r", encoding="utf-8") as f:
    meta = json.load(f)
components = []
for pkg in meta.get("packages", []):
    components.append({
        "type": "library",
        "name": pkg["name"],
        "version": pkg["version"],
        "purl": f"pkg:cargo/{pkg['name']}@{pkg['version']}",
    })
sbom = {
    "bomFormat": "CycloneDX",
    "specVersion": "1.5",
    "serialNumber": f"urn:uuid:{uuid.uuid4()}",
    "version": 1,
    "metadata": {"component": {"type": "application", "name": "aero-browser", "version": "0.1.0"}},
    "components": components,
}
with open(sys.argv[2], "w", encoding="utf-8") as f:
    json.dump(sbom, f, indent=2)
PYEOF
echo "Generated CycloneDX SBOM at $OUT"
