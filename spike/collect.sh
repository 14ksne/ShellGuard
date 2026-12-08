#!/usr/bin/env bash
# Collects the parsing spike sample (see docs/spike-parsing.md):
# 100 Dockerfiles (at least 10 with heredocs, about 20 multi-stage) and
# 100 Bash scripts (.sh / .bash) from public, non-fork, non-archived GitHub
# repositories under a permissive license.
#
# Usage:
#   bash spike/collect.sh                  # search GitHub, write spike/manifest.csv
#   bash spike/collect.sh --from-manifest  # download again the files listed in
#                                          # spike/manifest.csv, at their pinned SHA
#
# Files are stored as spike/corpus/<id>/<original name> (gitignored). Only the
# manifest is committed. Downloaded files are only written to disk as data:
# this script never executes, sources or makes them executable (EF-02), and
# never prints their content. It uses the GitHub API through `gh` with the
# single token of the logged-in user, and waits between calls to stay under
# the rate limits (code search: 10 requests per minute).

set -euo pipefail
umask 022

SPIKE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CORPUS_DIR="$SPIKE_DIR/corpus"
MANIFEST="$SPIKE_DIR/manifest.csv"

DOCKERFILE_TARGET=100
SCRIPT_TARGET=100
HEREDOC_TARGET=12      # at least 10, with a small margin
MULTISTAGE_TARGET=20
PER_REPO_MAX=2         # per kind, so that no repository dominates
MAX_BYTES=1048576
SEARCH_DELAY=7         # seconds between code search calls (10 per minute)
CORE_DELAY=0.3         # seconds between other API calls
MAX_SEARCH_CALLS=80

LICENSES=" MIT Apache-2.0 BSD-2-Clause BSD-3-Clause ISC 0BSD Unlicense "

ERR_FILE="$(mktemp)"
OUT_FILE="$(mktemp)"
TMP_FILE="$(mktemp)"
trap 'rm -f "$ERR_FILE" "$OUT_FILE" "$TMP_FILE"' EXIT

log() { printf '%s\n' "$*" >&2; }

# Waits until the rate limit that blocked the last call is reset.
wait_for_rate_limit() {
    local now reset_core remaining_core reset_search remaining_search wait
    now=$(date +%s)
    if read -r remaining_core reset_core remaining_search reset_search < <(
        gh api rate_limit --jq '[.resources.core.remaining, .resources.core.reset,
            .resources.code_search.remaining, .resources.code_search.reset] | @tsv' 2>/dev/null
    ); then
        wait=60
        if [[ $remaining_core == 0 ]]; then wait=$((reset_core - now + 5)); fi
        if [[ $remaining_search == 0 ]]; then wait=$((reset_search - now + 5)); fi
        ((wait < 10)) && wait=10
    else
        wait=60
    fi
    log "rate limited: waiting ${wait}s"
    sleep "$wait"
}

# Calls `gh api` with its output written to file $1, and retries only when
# the error is a rate limit. Each attempt overwrites the file.
api_to() {
    local out=$1 attempt
    shift
    for attempt in 1 2 3 4 5; do
        if gh api "$@" >"$out" 2>"$ERR_FILE"; then
            return 0
        fi
        if grep -qiE 'rate limit|HTTP 429' "$ERR_FILE"; then
            wait_for_rate_limit
            continue
        fi
        return 1
    done
    return 1
}

# Same as api_to, for small JSON answers filtered with --jq: prints them.
api() {
    api_to "$OUT_FILE" "$@" && cat "$OUT_FILE"
}

# Downloads one file at a pinned commit into $TMP_FILE.
download() {
    local repo=$1 sha=$2 path=$3
    sleep "$CORE_DELAY"
    api_to "$TMP_FILE" -H "Accept: application/vnd.github.raw+json" \
        "repos/$repo/contents/$path?ref=$sha"
}

# Accepts only paths that need no URL encoding.
safe_path() {
    [[ $1 =~ ^[A-Za-z0-9._/-]+$ && $1 != *..* ]]
}

# Rejects empty, oversized, binary and non-UTF-8 files.
valid_text_file() {
    local size
    size=$(wc -c <"$1")
    ((size > 0 && size <= MAX_BYTES)) || return 1
    # A NUL byte means binary.
    tr -d '\000' <"$1" | cmp -s - "$1" || return 1
    iconv -f UTF-8 -t UTF-8 "$1" >/dev/null 2>&1
}

# Same heuristics as examples/spike_parse.rs, used only to aim the sample.
has_heredoc() {
    grep -Eiq '^[[:space:]]*(RUN|COPY|ADD)[[:space:]].*<<-?["'\'']?[A-Za-z_]' "$1"
}
from_count() {
    grep -Eic '^[[:space:]]*FROM[[:space:]]' "$1" || true
}

store() {
    local id=$1 path=$2
    mkdir -p "$CORPUS_DIR/$id"
    cp "$TMP_FILE" "$CORPUS_DIR/$id/$(basename "$path")"
}

from_manifest() {
    [[ -f $MANIFEST ]] || { log "missing $MANIFEST"; exit 1; }
    local id kind repo sha path license date failed=0
    while IFS=, read -r -u 3 id kind repo sha path license date; do
        [[ $id == id ]] && continue
        if safe_path "$path" && download "$repo" "$sha" "$path" && valid_text_file "$TMP_FILE"; then
            store "$id" "$path"
            log "[$id] $repo $path"
        else
            log "[$id] FAILED $repo $path"
            failed=$((failed + 1))
        fi
    done 3<"$MANIFEST"
    log "done, $failed failed"
}

# --- Search mode -------------------------------------------------------------

declare -A REPO_META=()    # repo -> "license<TAB>sha", or "" if rejected
declare -A REPO_COUNT=()   # kind:repo -> files taken
declare -A SEEN_BLOB=()    # blob sha -> 1
dockerfiles=0 scripts=0 heredocs=0 multistage=0 search_calls=0
TODAY=$(date -u +%Y-%m-%d)

# Fills REPO_META for a repository: license allowlist, not a fork, not
# archived, and the commit SHA of its default branch.
repo_meta() {
    local repo=$1 license fork archived branch sha
    [[ -v REPO_META[$repo] ]] && return 0
    REPO_META[$repo]=""
    sleep "$CORE_DELAY"
    IFS=$'\t' read -r license fork archived branch < <(
        api "repos/$repo" --jq '[(.license.spdx_id // ""), .fork, .archived, .default_branch] | @tsv'
    ) || return 0
    [[ $LICENSES == *" $license "* && $fork == false && $archived == false ]] || return 0
    [[ $branch =~ ^[A-Za-z0-9._/-]+$ ]] || return 0
    sleep "$CORE_DELAY"
    sha=$(api "repos/$repo/commits/$branch" --jq .sha) || return 0
    [[ $sha =~ ^[0-9a-f]{40}$ ]] || return 0
    REPO_META[$repo]="$license"$'\t'"$sha"
}

# Prints "repo<TAB>path<TAB>blob sha" for one page of code search results.
search_page() {
    local query=$1 page=$2
    sleep "$SEARCH_DELAY"
    api -X GET search/code -f q="$query" -f per_page=100 -f page="$page" \
        --jq '.items[] | [.repository.full_name, .path, .sha] | @tsv'
}

# Processes the results of one query. $1 = kind (dockerfile|script),
# $2 = filter (any|heredoc|multistage), $3 = query, $4 = number of pages.
collect() {
    local kind=$1 filter=$2 query=$3 pages=$4 page repo path blob name meta license sha id
    local -a results
    for ((page = 1; page <= pages; page++)); do
        done_with "$kind" "$filter" && return 0
        search_calls=$((search_calls + 1))
        if ((search_calls > MAX_SEARCH_CALLS)); then
            log "too many search calls, stopping"
            return 0
        fi
        log "search: $query (page $page)"
        mapfile -t results < <(search_page "$query" "$page") || true
        ((${#results[@]} == 0)) && return 0
        for line in "${results[@]}"; do
            done_with "$kind" "$filter" && return 0
            IFS=$'\t' read -r repo path blob <<<"$line"
            name=$(basename "$path")
            case $kind in
                dockerfile) [[ $name == Dockerfile* ]] || continue ;;
                script) [[ $name == *.sh || $name == *.bash ]] || continue ;;
            esac
            safe_path "$path" || continue
            [[ -v SEEN_BLOB[$blob] ]] && continue
            ((${REPO_COUNT[$kind:$repo]:-0} < PER_REPO_MAX)) || continue
            repo_meta "$repo"
            meta=${REPO_META[$repo]}
            [[ -n $meta ]] || continue
            IFS=$'\t' read -r license sha <<<"$meta"
            download "$repo" "$sha" "$path" || continue
            valid_text_file "$TMP_FILE" || continue
            if [[ $kind == dockerfile ]]; then
                case $filter in
                    heredoc) has_heredoc "$TMP_FILE" || continue ;;
                    multistage) (($(from_count "$TMP_FILE") >= 2)) || continue ;;
                esac
                dockerfiles=$((dockerfiles + 1))
                id=$(printf 'd%03d' "$dockerfiles")
                has_heredoc "$TMP_FILE" && heredocs=$((heredocs + 1))
                (($(from_count "$TMP_FILE") >= 2)) && multistage=$((multistage + 1))
            else
                scripts=$((scripts + 1))
                id=$(printf 's%03d' "$scripts")
            fi
            SEEN_BLOB[$blob]=1
            REPO_COUNT[$kind:$repo]=$((${REPO_COUNT[$kind:$repo]:-0} + 1))
            store "$id" "$path"
            printf '%s,%s,%s,%s,%s,%s,%s\n' "$id" "$kind" "$repo" "$sha" "$path" "$license" "$TODAY" >>"$MANIFEST"
            log "[$id] $repo $path ($license)"
        done
    done
}

# True when the current phase has reached its target.
done_with() {
    local kind=$1 filter=$2
    if [[ $kind == script ]]; then
        ((scripts >= SCRIPT_TARGET))
        return
    fi
    ((dockerfiles >= DOCKERFILE_TARGET)) && return 0
    case $filter in
        heredoc) ((heredocs >= HEREDOC_TARGET)) ;;
        multistage) ((multistage >= MULTISTAGE_TARGET)) ;;
        *) return 1 ;;
    esac
}

search_mode() {
    if [[ -e $MANIFEST ]]; then
        log "$MANIFEST already exists: remove it to collect a new sample,"
        log "or use --from-manifest to download the files it lists."
        exit 1
    fi
    if [[ -d $CORPUS_DIR ]] && [[ -n $(ls -A "$CORPUS_DIR") ]]; then
        log "$CORPUS_DIR is not empty: remove it first."
        exit 1
    fi
    mkdir -p "$CORPUS_DIR"
    echo "id,kind,repo,commit_sha,path,spdx_license,date" >"$MANIFEST"

    # Dockerfiles with heredocs first, then multi-stage, then any.
    collect dockerfile heredoc 'EOF filename:Dockerfile' 3
    collect dockerfile heredoc 'EOT filename:Dockerfile' 2
    collect dockerfile heredoc '"dockerfile:1" EOF filename:Dockerfile' 2
    collect dockerfile multistage '"COPY --from" filename:Dockerfile' 2
    collect dockerfile multistage '"AS builder" filename:Dockerfile' 2
    local term
    for term in apt-get alpine python node golang java nginx rust ubuntu pip npm ENTRYPOINT; do
        collect dockerfile any "$term filename:Dockerfile" 1
    done

    for term in entrypoint install build deploy docker apt-get curl set; do
        collect script any "$term extension:sh" 1
    done
    for term in echo bash; do
        collect script any "$term extension:bash" 1
    done
    collect script any 'set extension:sh' 3

    log "done: $dockerfiles Dockerfiles ($heredocs with heredocs, $multistage multi-stage), $scripts scripts"
    if ((dockerfiles < DOCKERFILE_TARGET || scripts < SCRIPT_TARGET || heredocs < 10)); then
        log "WARNING: targets not reached"
        exit 1
    fi
}

case ${1:-} in
    --from-manifest) from_manifest ;;
    "") search_mode ;;
    *) log "usage: bash spike/collect.sh [--from-manifest]"; exit 1 ;;
esac
