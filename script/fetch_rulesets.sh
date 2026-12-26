#!/bin/bash
# The built-in rule-sets of the route presets (throneproj/routeprofiles Profile_*). Throne passes them to the core as
# initial_path, so the first start of a preset does not depend on downloading them.
set -euo pipefail

DIR="${1:?usage: fetch_rulesets.sh <dir> [srslist.h]}"
LIST="${2:-build/srslist.h}"
NAMES=(
    geoip-cn geosite-cn geosite-geolocation-cn geosite-category-anticensorship geosite-gfw geosite-greatfire
    geoip-ir geosite-ir
    geoip-ru geosite-ru geosite-category-ru geosite-ru-available-only-inside geoip-ru-blocked geosite-ru-blocked
)

mkdir -p "$DIR"
fetch_rule() {
    local url="$1" destination="$2" api
    if curl -fLsS --retry 3 --retry-all-errors -o "$destination" "$url"; then return; fi
    if [[ "$url" =~ ^https://raw.githubusercontent.com/([^/]+)/([^/]+)/([^/]+)/(.*)$ ]]; then
        api="https://api.github.com/repos/${BASH_REMATCH[1]}/${BASH_REMATCH[2]}/contents/${BASH_REMATCH[4]}?ref=${BASH_REMATCH[3]}"
        if [[ -n "${GH_TOKEN:-}" ]]; then
            printf 'header = "Authorization: Bearer %s"\n' "$GH_TOKEN" |
                curl -fLsS --retry 3 --retry-all-errors --config - -H 'Accept: application/vnd.github.raw+json' -o "$destination" "$api"
        else
            curl -fLsS --retry 3 --retry-all-errors -H 'Accept: application/vnd.github.raw+json' -o "$destination" "$api"
        fi
    else
        echo "No GitHub API fallback for $url" >&2
        return 1
    fi
}
for name in "${NAMES[@]}"; do
    url=$(sed -n "s|.*{\"$name\", *\"\([^\"]*\)\"}.*|\1|p" "$LIST")
    [[ -n "$url" ]] || { echo "$name is not in $LIST" >&2; exit 1; }
    fetch_rule "$url" "$DIR/$name.srs"
    [[ "$(head -c 3 "$DIR/$name.srs")" == SRS ]] || { echo "$name from $url is not a binary rule-set" >&2; exit 1; }
done
