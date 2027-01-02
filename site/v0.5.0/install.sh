#!/bin/sh
# Kakoi public bootstrap. Safe to run as: curl -fsSL https://saku0512.github.io/Kakoi/v0.5.0/install.sh | sh
set -eu
umask 077

repo=https://github.com/Saku0512/Kakoi
prefix=${KAKOI_INSTALL_PREFIX:-"$HOME/.local"}
root=$prefix/opt/kakoi
versions=$root/versions
current=$root/current
bin=$prefix/bin
temp=
activation=
stage=
lock=
fancy=
if [ -t 1 ] && [ -t 2 ] && [ -z "${NO_COLOR:-}" ] && [ "${TERM:-dumb}" != dumb ]; then
    fancy=1
fi
banner() {
    if [ -z "$fancy" ]; then
        printf 'Kakoi compiler installer\n'
        return
    fi
    printf '\033[1;36m'
    cat <<'EOF'
 _  __     _         _
| |/ /__ _| | _____ (_)
| ' // _` | |/ / _ \| |
| . \ (_| |   < (_) | |
|_|\_\__,_|_|\_\___/|_|
EOF
    printf '\033[0m'
    printf '\033[1;35m  +-------------------------------------+\n'
    printf '  |  KAKOI / compiler installer         |\n'
    printf '  +-------------------------------------+\033[0m\n'
}
progress() {
    if [ -z "$fancy" ]; then
        printf '  %s\n' "$2"
        return
    fi
    case $1 in
        1) bar='#----' ;;
        2) bar='##---' ;;
        3) bar='###--' ;;
        4) bar='####-' ;;
        5) bar='#####' ;;
        *) fail 'invalid installer progress step' ;;
    esac
    printf '  \033[1;32m[%s]\033[0m \033[1;36m%s/5\033[0m  %s\n' "$bar" "$1" "$2"
}
ready() {
    if [ -n "$fancy" ] && [ "$action" = install ]; then
        printf '\033[1;32m  +-------------------------------------+\n'
        printf '  |  [OK] Kakoi is ready                |\n'
        printf '  +-------------------------------------+\033[0m\n'
        printf '  Version  %s\n  Target   %s\n  PATH     %s\n' "${tag#v}" "$target" "$bin"
    else
        printf 'Kakoi %s (%s) active. Add %s to PATH.\n' "${tag#v}" "$target" "$bin"
    fi
}
fail() { printf 'Kakoi install: %s\n' "$*" >&2; exit 1; }
cleanup() {
    if [ -n "$temp" ]; then rm -rf "$temp"; fi
    if [ -n "$activation" ]; then rm -rf "$activation"; fi
    if [ -n "$stage" ]; then rm -rf "$stage"; fi
    if [ -n "$lock" ]; then rmdir "$lock"; fi
}
trap cleanup EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

case $prefix in /*) ;; *) fail 'KAKOI_INSTALL_PREFIX must be absolute';; esac
case $prefix in *[!/]*) ;; *) fail 'refusing a filesystem-root prefix';; esac
for directory in "$prefix" "$prefix/opt" "$root" "$versions" "$bin"; do
    [ ! -L "$directory" ] || fail "linked installation directory: $directory"
done

valid_tag() {
    case $1 in v[0-9]*.[0-9]*.[0-9]*)
        printf '%s\n' "$1" | LC_ALL=C grep -Eq '^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$' ;;
        *) return 1 ;;
    esac
}

host_target() {
    system=$(uname -s)
    machine=$(uname -m)
    case $machine in x86_64|amd64) arch=x86_64;; aarch64|arm64) arch=aarch64;; *) fail "unsupported architecture: $machine";; esac
    case $system in
        Darwin) printf '%s-apple-darwin\n' "$arch" ;;
        Linux)
            libc=
            if command -v getconf >/dev/null 2>&1; then
                glibc=$(getconf GNU_LIBC_VERSION 2>/dev/null || :)
                case $glibc in 'glibc '*) libc=gnu;; esac
            fi
            if command -v ldd >/dev/null 2>&1; then
                ldd_version=$(ldd --version 2>&1 || :)
                case $ldd_version in
                    *musl*) [ "$libc" != gnu ] || fail 'ambiguous Linux libc'; libc=musl ;;
                    *'GNU libc'*|*GLIBC*|*glibc*) [ "$libc" != musl ] || fail 'ambiguous Linux libc'; libc=gnu ;;
                esac
            fi
            [ -n "$libc" ] || fail 'unknown Linux libc (GNU/musl required)'
            printf '%s-unknown-linux-%s\n' "$arch" "$libc" ;;
        *) fail "unsupported operating system: $system" ;;
    esac
}

hash_file() {
    if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | awk '{print $1}'
    elif command -v shasum >/dev/null 2>&1; then shasum -a 256 "$1" | awk '{print $1}'
    else fail 'sha256sum or shasum is required'; fi
}

# Release metadata is generated as canonical, indented JSON by native_release.py.
# This parser accepts only a single, simple quoted value. It never evaluates data.
field() {
    awk -v key="\"$2\":" '
        substr($0, 1, length(key) + 2) == "  " key {
            if (++n != 1 || NF != 2 || $2 !~ /^"[A-Za-z0-9._:+-]+",?$/) exit 2
            value=$2; sub(/^"/, "", value); sub(/",?$/, "", value)
        }
        END { if (n != 1) exit 2; print value }
    ' "$1" || fail "invalid $2 in $1"
}

expected_hash() {
    awk -v file="$2" '
        $2 == file { if (++n != 1 || NF != 2 || $1 !~ /^[0-9a-f]+$/ || length($1) != 64) exit 2; value=$1 }
        END { if (n != 1) exit 2; print value }
    ' "$1" || fail "missing or duplicate checksum: $2"
}

verify_hash() {
    expected=$(expected_hash "$1" "$3")
    [ "$(hash_file "$2")" = "$expected" ] || fail "checksum mismatch: $3"
}

download() {
    curl -fsSL --proto '=https' --tlsv1.2 --connect-timeout 5 --max-time 120 -o "$temp/$1" "$repo/releases/download/$tag/$1" || fail "download failed: $1"
    [ -s "$temp/$1" ] || fail "empty download: $1"
}

lock_prefix() {
    mkdir -p "$root"
    lock=$root/.install-lock
    if ! mkdir "$lock" 2>/dev/null; then
        lock=
        fail 'another installer is active or a stale .install-lock remains'
    fi
}

verify_payload() {
    package=$1
    [ -d "$package" ] && [ ! -L "$package" ] || fail 'invalid package directory'
    [ "$(field "$package/manifest.json" version)" = "${tag#v}" ] || fail 'package version mismatch'
    [ "$(field "$package/manifest.json" target)" = "$target" ] || fail 'package target mismatch'
    [ "$(field "$package/manifest.json" revision)" = "$revision" ] || fail 'package revision mismatch'
    awk '
        /"files": \{/ { inside=1; next }
        inside && /^[[:space:]]*}/ { inside=0; next }
        inside {
            path=$1; gsub(/"|:/, "", path)
            hash=$2; gsub(/"|,/, "", hash)
            if (NF != 2 || hash !~ /^[0-9a-f]+$/ || length(hash) != 64 || seen[path]++) exit 2
            print hash, path
            n++
        }
        END { if ((n != 11 && n != 16 && n != 25) || inside) exit 2 }
    ' "$package/manifest.json" > "$temp/files" || fail 'invalid package file manifest'
    awk '{print $2}' "$temp/files" | LC_ALL=C sort > "$temp/paths"
    cat > "$temp/legacy-paths" <<'EOF'
INSTALL.md
LICENSE
NOTICES.md
bin/kakoi
bin/kakoic
examples/battle.koi
examples/clock.koi
examples/functions.koi
examples/sum.koi
install.py
lib/kakoi/libkakoi_runtime.a
EOF
    cat "$temp/legacy-paths" > "$temp/current-paths"
    cat >> "$temp/current-paths" <<'EOF'
examples/rejected/reservation-empty.koi
examples/rejected/reservation-name.koi
examples/rejected/reservation-reversed.koi
examples/rejected/reservation-swapped-ids.koi
examples/reservation.koi
EOF
    LC_ALL=C sort -o "$temp/current-paths" "$temp/current-paths"
    cat "$temp/current-paths" > "$temp/v040-paths"
    cat >> "$temp/v040-paths" <<'EOF'
examples/booking-batch.koi
examples/prorated-charge.koi
examples/rejected/booking-batch-duplicate.koi
examples/rejected/booking-batch-index.koi
examples/rejected/booking-batch-invariant.koi
examples/rejected/booking-batch-unsorted.koi
examples/rejected/prorated-charge-invalid-correction.koi
examples/rejected/prorated-charge-overflow.koi
examples/rejected/prorated-charge-zero-divisor.koi
EOF
    LC_ALL=C sort -o "$temp/v040-paths" "$temp/v040-paths"
    if cmp -s "$temp/paths" "$temp/legacy-paths"; then
        expected_layout=12:5
    elif cmp -s "$temp/paths" "$temp/current-paths"; then
        expected_layout=17:6
    elif cmp -s "$temp/paths" "$temp/v040-paths"; then
        expected_layout=26:6
    else
        fail 'mixed or incomplete package file manifest'
    fi
    while read -r expected path; do
        case $path in
            bin/kakoi|bin/kakoic|lib/kakoi/libkakoi_runtime.a|LICENSE|NOTICES.md|INSTALL.md|install.py|examples/clock.koi|examples/battle.koi|examples/sum.koi|examples/functions.koi|examples/reservation.koi|examples/rejected/reservation-reversed.koi|examples/rejected/reservation-empty.koi|examples/rejected/reservation-name.koi|examples/rejected/reservation-swapped-ids.koi|examples/prorated-charge.koi|examples/booking-batch.koi|examples/rejected/prorated-charge-zero-divisor.koi|examples/rejected/prorated-charge-overflow.koi|examples/rejected/prorated-charge-invalid-correction.koi|examples/rejected/booking-batch-duplicate.koi|examples/rejected/booking-batch-unsorted.koi|examples/rejected/booking-batch-index.koi|examples/rejected/booking-batch-invariant.koi) ;;
            *) fail "unexpected package file: $path" ;;
        esac
        [ -f "$package/$path" ] && [ ! -L "$package/$path" ] || fail "missing package file: $path"
        [ "$(hash_file "$package/$path")" = "$expected" ] || fail "modified package file: $path"
    done < "$temp/files"
    find "$package" ! -type f ! -type d -print > "$temp/special"
    [ ! -s "$temp/special" ] || fail 'special or linked package files'
    find "$package" -type f -print > "$temp/inventory"
    inventory_count=$(wc -l < "$temp/inventory" | tr -d ' ')
    find "$package" -type d -print > "$temp/directories"
    directory_count=$(wc -l < "$temp/directories" | tr -d ' ')
    [ "$inventory_count:$directory_count" = "$expected_layout" ] ||
        fail 'extra package files or directories'
}

launcher() {
    name=$1
    out=$2
    cat > "$out" <<EOF
#!/bin/sh
# Kakoi managed launcher
base=\$(CDPATH= cd "\$(dirname "\$0")/../opt/kakoi" && pwd) || exit 1
selected=\$(cat "\$base/current") || exit 1
case \$selected in kakoi-*+g*-*) ;; *) exit 1;; esac
case \$selected in *[!A-Za-z0-9._+-]*) exit 1;; esac
exec "\$base/versions/\$selected/bin/$name" "\$@"
EOF
    chmod 755 "$out"
}

activate() {
    selected=$1
    mkdir -p "$root" "$bin"
    activation=$(mktemp -d "$root/.activate.XXXXXXXX") || fail 'cannot stage activation'
    for name in kakoi kakoic; do
        launcher "$name" "$activation/$name"
        if [ -e "$bin/$name" ] || [ -L "$bin/$name" ]; then
            [ -f "$bin/$name" ] && [ ! -L "$bin/$name" ] && cmp -s "$activation/$name" "$bin/$name" || fail "refusing to replace $bin/$name"
        fi
    done
    for name in kakoi kakoic; do
        [ -e "$bin/$name" ] || mv "$activation/$name" "$bin/$name"
    done
    if [ -e "$current" ] || [ -L "$current" ]; then
        [ -f "$current" ] && [ ! -L "$current" ] || fail 'current is not a managed file'
        existing=$(cat "$current")
        case $existing in kakoi-*"-$target") ;; *) fail 'unexpected active version' ;; esac
    fi
    printf '%s\n' "$selected" > "$activation/next"
    mv -f "$activation/next" "$current"
    ready
}

select_installed() {
    wanted=$1
    valid_tag "$wanted" || fail 'expected version vX.Y.Z'
    selected=
    for path in "$versions/kakoi-${wanted#v}+g"*"-$target"; do
        [ -d "$path" ] && [ ! -L "$path" ] || continue
        [ -z "$selected" ] || fail "multiple builds of $wanted installed"
        selected=${path##*/}
    done
    [ -n "$selected" ] || fail "no installed $wanted for $target"
    tag=$wanted
    revision=$(field "$versions/$selected/manifest.json" revision)
    [ "$selected" = "kakoi-${tag#v}+g$(printf '%.12s' "$revision")-$target" ] || fail 'installed version name mismatch'
    verify_payload "$versions/$selected"
}

action=${1:-install}
[ "$#" -le 2 ] || fail 'usage: install.sh [install|rollback|uninstall] [vX.Y.Z]'
case $action in install|rollback|uninstall) ;; *) fail 'unknown action' ;; esac
target=$(host_target)
temp=$(mktemp -d "${TMPDIR:-/tmp}/kakoi-bootstrap.XXXXXXXX") || fail 'cannot stage download'

if [ "$action" = rollback ] || [ "$action" = uninstall ]; then
    lock_prefix
    if [ "$#" -eq 2 ]; then wanted=$2
    else
        [ -f "$current" ] && [ ! -L "$current" ] || fail 'no active installation'
        selected=$(cat "$current")
        case $selected in kakoi-*) ;; *) fail 'unexpected active version' ;; esac
        wanted=v${selected#kakoi-}; wanted=${wanted%%+g*}
    fi
    select_installed "$wanted"
    if [ "$action" = rollback ]; then activate "$selected"; exit 0; fi
    if [ -f "$current" ] && [ ! -L "$current" ] && [ "$(cat "$current")" = "$selected" ]; then
        rm "$current"
        for name in kakoi kakoic; do
            launcher "$name" "$temp/$name"
            if [ -f "$bin/$name" ] && cmp -s "$temp/$name" "$bin/$name"; then rm "$bin/$name"; fi
        done
    fi
    rm -r "$versions/$selected"
    printf 'Removed Kakoi %s (%s).\n' "${tag#v}" "$target"
    exit 0
fi

banner
progress 1 'Finding the requested release'
if [ "$#" -eq 2 ]; then tag=$2; valid_tag "$tag" || fail 'expected version vX.Y.Z'
else
    effective=$(curl -fsSL --proto '=https' --tlsv1.2 --connect-timeout 5 --max-time 15 -o /dev/null -w '%{url_effective}' "$repo/releases/latest") || fail 'cannot resolve latest stable release'
    case $effective in "$repo/releases/tag/"*) tag=${effective##*/} ;; *) fail "unexpected latest-release redirect: $effective" ;; esac
    valid_tag "$tag" || fail "invalid release tag: $tag"
fi
progress 2 "Downloading $tag for $target"
download SHA256SUMS
download candidate.json
progress 3 'Verifying release checksums'
verify_hash "$temp/SHA256SUMS" "$temp/candidate.json" candidate.json
[ "$(field "$temp/candidate.json" tag)" = "$tag" ] || fail 'release tag mismatch'
[ "$(field "$temp/candidate.json" compiler)" = "${tag#v}" ] || fail 'compiler version mismatch'
revision=$(field "$temp/candidate.json" revision)
printf '%s\n' "$revision" | LC_ALL=C grep -Eq '^[0-9a-f]{40}$' || fail 'invalid release revision'
if [ -n "${KAKOI_EXPECT_REVISION:-}" ]; then
    [ "$revision" = "$KAKOI_EXPECT_REVISION" ] || fail 'release tag and candidate revision differ'
fi
stem=kakoi-${tag#v}+g$(printf '%.12s' "$revision")-$target
archive=$stem.tar.gz
metadata=$stem.dependencies.json
download "$archive"
download "$stem.sha256"
download "$metadata"
verify_hash "$temp/SHA256SUMS" "$temp/$archive" "$archive"
verify_hash "$temp/SHA256SUMS" "$temp/$stem.sha256" "$stem.sha256"
verify_hash "$temp/SHA256SUMS" "$temp/$metadata" "$metadata"
[ "$(cat "$temp/$stem.sha256")" = "$(hash_file "$temp/$archive")  $archive" ] || fail 'archive sidecar mismatch'
[ "$(field "$temp/$metadata" target)" = "$target" ] || fail 'metadata target mismatch'
[ "$(field "$temp/$metadata" version)" = "${tag#v}" ] || fail 'metadata version mismatch'
[ "$(field "$temp/$metadata" revision)" = "$revision" ] || fail 'metadata revision mismatch'
[ "$(field "$temp/$metadata" archive_sha256)" = "$(hash_file "$temp/$archive")" ] || fail 'metadata archive mismatch'

progress 4 'Checking the package contents'
tar -tzf "$temp/$archive" > "$temp/entries" || fail 'invalid archive'
entry_count=$(wc -l < "$temp/entries" | tr -d ' ')
case $entry_count in 12|17|26) ;; *) fail 'wrong archive inventory' ;; esac
awk -v stem="$stem/" '
    { if (index($0, stem) != 1 || seen[$0]++) exit 2
      path=substr($0, length(stem)+1)
      if (path !~ /^(bin\/(kakoi|kakoic)|lib\/kakoi\/libkakoi_runtime\.a|LICENSE|NOTICES\.md|INSTALL\.md|install\.py|manifest\.json|examples\/(clock|battle|sum|functions|reservation|prorated-charge|booking-batch)\.koi|examples\/rejected\/(reservation-(reversed|empty|name|swapped-ids)|prorated-charge-(zero-divisor|overflow|invalid-correction)|booking-batch-(duplicate|unsorted|index|invariant))\.koi)$/) exit 2
    }
' "$temp/entries" || fail 'unsafe archive entries'
tar -tvzf "$temp/$archive" | awk 'substr($1,1,1) != "-" { bad=1 } END { exit bad }' || fail 'archive contains non-regular entries'
mkdir "$temp/unpack"
tar -xzf "$temp/$archive" -C "$temp/unpack" || fail 'archive extraction failed'
verify_payload "$temp/unpack/$stem"
lock_prefix
mkdir -p "$versions"
if [ -e "$versions/$stem" ] || [ -L "$versions/$stem" ]; then
    [ ! -L "$versions/$stem" ] || fail 'linked installed version'
    verify_payload "$versions/$stem"
    if [ "${KAKOI_REQUIRE_DOCTOR:-}" = 1 ]; then
        "$versions/$stem/bin/kakoi" doctor || fail 'candidate doctor failed; previous version remains active'
    fi
else
    stage=$(mktemp -d "$versions/.stage.XXXXXXXX") || fail 'cannot stage installed version'
    mv "$temp/unpack/$stem" "$stage/package" || fail 'cannot copy staged version'
    verify_payload "$stage/package"
    if [ "${KAKOI_REQUIRE_DOCTOR:-}" = 1 ]; then
        "$stage/package/bin/kakoi" doctor || fail 'candidate doctor failed; previous version remains active'
    fi
    mv "$stage/package" "$versions/$stem" || fail 'cannot publish staged version'
fi
progress 5 'Activating Kakoi'
activate "$stem"
