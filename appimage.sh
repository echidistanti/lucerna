#!/bin/sh
# Costruisce l'AppImage: runtime ufficiale type2 + immagine squashfs (serve squashfs-tools).
set -e
cd "$(dirname "$0")"
cargo build --release
runtime=target/runtime-x86_64
[ -f "$runtime" ] || curl -sSLf -o "$runtime" https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-x86_64
rm -rf target/AppDir && mkdir -p target/AppDir/usr/bin
cp target/release/lucerna target/AppDir/usr/bin/
cp assets/lucerna.png assets/lucerna.desktop target/AppDir/
ln -s lucerna.png target/AppDir/.DirIcon
# script invece di symlink: così il processo si chiama "lucerna" e non "AppRun" (ps, pkill -x lucerna)
printf '#!/bin/sh\nexec "$(dirname "$0")/usr/bin/lucerna" "$@"\n' > target/AppDir/AppRun
chmod +x target/AppDir/AppRun
mksquashfs target/AppDir target/appdir.squashfs -root-owned -noappend -comp zstd -quiet
version=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
out="Lucerna-$version-x86_64.AppImage"
cat "$runtime" target/appdir.squashfs > "$out"
chmod +x "$out"
echo "$out"
