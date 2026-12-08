#!/bin/sh
# Costruisce l'AppImage: runtime ufficiale type2 + immagine squashfs (serve squashfs-tools).
# Scrive anche le informazioni di aggiornamento nel runtime e il file .zsync (serve zsyncmake, pacchetto zsync).
set -e
cd "$(dirname "$0")"
command -v zsyncmake >/dev/null || { echo "serve zsyncmake (pacchetto zsync)" >&2; exit 1; }
cargo build --release
runtime=target/runtime-x86_64
[ -f "$runtime" ] || curl -sSLf -o "$runtime" https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-x86_64
# informazioni di aggiornamento nella sezione .upd_info del runtime: Gear Lever, AppImageUpdate e simili le leggono da lì
upd='gh-releases-zsync|echidistanti|lucerna|latest|Lucerna-*-x86_64.AppImage.zsync'
off=$(readelf -S -W "$runtime" | sed -n 's/.*\.upd_info *[A-Z]* *[0-9a-f]* *\([0-9a-f]*\).*/\1/p')
[ -n "$off" ] || { echo "il runtime non ha la sezione .upd_info" >&2; exit 1; }
cp "$runtime" target/runtime-upd
printf '%s' "$upd" | dd of=target/runtime-upd bs=1 seek=$((0x$off)) conv=notrunc 2>/dev/null
version=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
rm -rf target/AppDir && mkdir -p target/AppDir/usr/bin
cp target/release/lucerna target/AppDir/usr/bin/
cp assets/lucerna.png target/AppDir/
sed "s/^Type=Application$/Type=Application\nX-AppImage-Version=$version/" assets/lucerna.desktop > target/AppDir/lucerna.desktop
ln -s lucerna.png target/AppDir/.DirIcon
# script invece di symlink: così il processo si chiama "lucerna" e non "AppRun" (ps, pkill -x lucerna)
printf '#!/bin/sh\nexec "$(dirname "$0")/usr/bin/lucerna" "$@"\n' > target/AppDir/AppRun
chmod +x target/AppDir/AppRun
mksquashfs target/AppDir target/appdir.squashfs -root-owned -noappend -comp zstd -quiet
out="Lucerna-$version-x86_64.AppImage"
cat target/runtime-upd target/appdir.squashfs > "$out"
chmod +x "$out"
zsyncmake -u "$out" -o "$out.zsync" "$out"
echo "$out"
echo "$out.zsync"
