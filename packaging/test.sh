#!/bin/sh
# Installs the Debian package in the systems that it is made for, and tries it:
#   packaging/test.sh target/debian/midiweaver_*_arm64.deb
# It needs Docker, on a computer with the same kind of processor.
set -eu
package=$(realpath "$1")
# Raspberry Pi OS is made from them. Nothing can be heard there, and there is no Pi.
for image in \
  debian:bookworm@sha256:b67460dbc208490b4a9bc304fbf64bdbba683ac535343686e2fe5639eeffd9e6 \
  debian:trixie@sha256:db311a288aef4e4e0a3c2c1de9a948150774c7a16ac449fc117c899faff8902c
do
  echo "== ${image%@*}"
  docker run --rm --interactive --volume "$package:/midiweaver.deb:ro" "$image" bash -eu <<'END'
export DEBIAN_FRONTEND=noninteractive
# Long, and only useful when it fails.
quietly() { "$@" > /log 2>&1 || { cat /log; exit 1; }; }
quietly apt-get update
quietly apt-get install -y --no-install-recommends /midiweaver.deb
echo "installed"
useradd --create-home pi
cat > /try.sh <<'TRY'
set -eu
midiweaver ports > /dev/null 2>&1 || echo "no MIDI here, as expected"
for example in /usr/share/doc/midiweaver/examples/*/; do
  midiweaver check "$example" > /dev/null || { echo "$example is refused"; exit 1; }
done
echo "the examples are right"
cp -r /usr/share/doc/midiweaver/examples/06-scenes ~/midiweaver
midiweaver web ~/midiweaver > /dev/null &
trap 'kill $!' EXIT
for _ in $(seq 50); do
  if exec 3<> /dev/tcp/127.0.0.1/8080; then break; fi 2> /dev/null
  sleep 0.1
done
printf 'GET / HTTP/1.1\r\nHost: pi.local\r\n\r\n' >&3
head -1 <&3 | grep -q "200 OK"
echo "the page is there"
TRY
su pi -c "bash /try.sh"
# Restarts the services after an update. Without systemd, it does nothing.
/var/lib/dpkg/info/midiweaver.postinst configure 0.0.0
# The services only start with the system, but their files can be read.
quietly apt-get install -y --no-install-recommends systemd
systemd-analyze verify midiweaver@pi.service midiweaver-web@pi.service
echo "the services are right"
quietly apt-get purge -y midiweaver
test ! -e /usr/bin/midiweaver
echo "removed"
END
done
