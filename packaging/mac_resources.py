"""Produce Info.plist and .icns resources without downloading any GUI assets."""
import plistlib
import struct
import subprocess
import sys
import zlib
from pathlib import Path


def chunk(kind, data):
    return (struct.pack(">I", len(data)) + kind + data +
            struct.pack(">I", zlib.crc32(kind + data)))


def image(size, raw):
    if len(raw) != size * size * 4:
        raise ValueError("Incomplete RGBA data")
    rows = b"".join(b"\0" + raw[i:i+size*4] for i in range(0, len(raw), size*4))
    header = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) +
            chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))


def resources(contents, binary, name, version, symbol, root):
    data = {
        "CFBundleDevelopmentRegion": "zh_CN",
        "CFBundleDisplayName": name,
        "CFBundleName": name,
        "CFBundleIdentifier": "org.everythingcli." + ("labeldesk" if symbol == "label" else "desktop"),
        "CFBundlePackageType": "APPL",
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundleExecutable": binary,
        "CFBundleVersion": version,
        "CFBundleShortVersionString": version,
        "CFBundleIconFile": "AppIcon.icns",
        "NSPrincipalClass": "NSApplication",
        "NSHighResolutionCapable": True,
        "LSMinimumSystemVersion": "13.0",
        "NSHumanReadableCopyright": "© 2026 everythingcli contributors",
    }
    if symbol == "main":
        data["NSAccessibilityUsageDescription"] = "用于识别和操作你选择的软件窗口，以试运行或调用已授权的动作。"
    (contents / "Info.plist").write_bytes(plistlib.dumps(data))
    folder = root / (symbol + ".iconset")
    folder.mkdir()
    for size in (16, 32, 128, 256, 512):
        for factor, suffix in ((1, ""), (2, "@2x")):
            n = size * factor
            raw = subprocess.check_output([str(root / "icons"), "rgba", str(n), symbol])
            (folder / f"icon_{size}x{size}{suffix}.png").write_bytes(image(n, raw))
    subprocess.run(["iconutil", "-c", "icns", str(folder),
                    "-o", str(contents / "Resources/AppIcon.icns")], check=True)


if __name__ == "__main__":
    app, version, work = sys.argv[1:]
    base = Path(app) / "Contents"
    resources(base, "everythingcli-desktop", "everythingcli", version, "main", Path(work))
    resources(base / "Helpers/LabelDesk.app/Contents", "LabelDesk", "LabelDesk", version,
              "label", Path(work))
