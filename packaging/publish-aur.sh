#!/usr/bin/env bash
# Publish PKGBUILD and .SRCINFO to the AUR.
# AUR accepts package updates over SSH. There is no upload API key.
# The private key is read from AUR_SSH_PRIVATE_KEY, or from AUR_API_KEY
# when that secret holds the same SSH private key.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
pkgname=ui-workspace
tag=${1:-}
repo=${GITHUB_REPOSITORY:-}
tarball=${2:-}

if [[ -z "$tag" || -z "$repo" || -z "$tarball" ]]; then
  echo "usage: publish-aur.sh <tag> <source-tarball>" >&2
  exit 1
fi

key=${AUR_SSH_PRIVATE_KEY:-${AUR_API_KEY:-}}
if [[ -z "${key//[[:space:]]/}" ]]; then
  echo "AUR publish skipped: set AUR_SSH_PRIVATE_KEY to the AUR SSH private key."
  exit 0
fi

pkgver=${tag#v}
expected="v$pkgver"
if [[ "$tag" != "$expected" ]]; then
  echo "tag must look like v0.1.0, got: $tag" >&2
  exit 1
fi

cargo_ver=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)
if [[ "$cargo_ver" != "$pkgver" ]]; then
  echo "tag $tag does not match Cargo.toml version $cargo_ver" >&2
  exit 1
fi

if [[ ! -f "$tarball" ]]; then
  echo "missing source tarball: $tarball" >&2
  exit 1
fi

checksum=$(sha256sum "$tarball" | awk '{print $1}')
workdir=$(mktemp -d)
trap 'rm -r "$workdir"' EXIT

install -d -m700 "$workdir/ssh"
printf '%s\n' "$key" > "$workdir/ssh/aur"
chmod 600 "$workdir/ssh/aur"
cp "$root/packaging/aur-known-hosts" "$workdir/ssh/known_hosts"
chmod 644 "$workdir/ssh/known_hosts"

fingerprint=$(ssh-keygen -lf "$workdir/ssh/known_hosts" | awk '{print $2}')
if [[ "$fingerprint" != "SHA256:RFzBCUItH9LZS0cKB5UE6ceAYhBD5C8GeOBip8Z11+4" ]]; then
  echo "AUR host key fingerprint mismatch: $fingerprint" >&2
  exit 1
fi

export GIT_SSH_COMMAND="ssh -o IdentitiesOnly=yes -i $workdir/ssh/aur -o UserKnownHostsFile=$workdir/ssh/known_hosts -o StrictHostKeyChecking=yes -o HostKeyAlgorithms=ssh-ed25519"

aurdir="$workdir/aur"
if ! git clone "ssh://aur@aur.archlinux.org/${pkgname}.git" "$aurdir"; then
  mkdir -p "$aurdir"
  git -C "$aurdir" init -b master
  git -C "$aurdir" remote add origin "ssh://aur@aur.archlinux.org/${pkgname}.git"
fi

url="https://github.com/${repo}"
sed \
  -e "s|^pkgver=.*|pkgver=$pkgver|" \
  -e "s|^pkgrel=.*|pkgrel=1|" \
  -e "s|^url=.*|url='$url'|" \
  -e "s|^source=.*|source=(\"\$pkgname-\$pkgver.tar.gz::\$url/releases/download/v\$pkgver/\$pkgname-\$pkgver.tar.gz\")|" \
  -e "s|^sha256sums=.*|sha256sums=('$checksum')|" \
  "$root/PKGBUILD" > "$aurdir/PKGBUILD"

(
  cd "$aurdir"
  makepkg --printsrcinfo > .SRCINFO
)

git -C "$aurdir" add PKGBUILD .SRCINFO
if git -C "$aurdir" diff --cached --quiet; then
  echo "AUR already has $pkgname $pkgver"
  exit 0
fi

name=${AUR_USERNAME:-${GITHUB_ACTOR:-ui-workspace}}
email=${AUR_EMAIL:-"${name}@users.noreply.github.com"}
git -C "$aurdir" \
  -c user.name="$name" \
  -c user.email="$email" \
  commit -m "Update $pkgname to $pkgver"

for attempt in 1 2 3 4 5 6; do
  if git -C "$aurdir" push origin HEAD:master; then
    echo "published https://aur.archlinux.org/packages/$pkgname"
    exit 0
  fi
  echo "AUR push failed, retry $attempt"
  sleep 20
done

echo "AUR push failed" >&2
exit 1
