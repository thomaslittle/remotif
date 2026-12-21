#!/usr/bin/env python3
"""Rasterize approved SVGs only. Requires resvg-py and Pillow."""
from __future__ import annotations
import hashlib
import io
import json
import re
import shutil
import xml.etree.ElementTree as ET
from pathlib import Path
import resvg_py
from PIL import Image
ROOT = Path(__file__).resolve().parent
REPO = ROOT.parent
BG = "#141414"
ALIASES = {"icon.svg": "remotif-icon.svg", "icon-light.svg": "remotif-icon-dark.svg",
           "wordmark.svg": "remotif-wordmark-dark.svg", "wordmark-light.svg": "remotif-wordmark-light.svg"}

def render(source: str, width: int) -> Image.Image:
    return Image.open(io.BytesIO(resvg_py.svg_to_bytes(svg_path=str(ROOT / source), width=width,
                     skip_system_fonts=True))).convert("RGBA")

def save(image: Image.Image, destination: Path) -> None:
    destination.parent.mkdir(parents=True, exist_ok=True)
    image.save(destination)
    print(destination.relative_to(REPO))

def canvas(width: int, height: int, content_width: int, destination: Path) -> None:
    image = render("remotif-wordmark-dark.svg", content_width)
    result = Image.new("RGBA", (width, height), BG)
    result.alpha_composite(image, ((width-image.width)//2, (height-image.height)//2))
    save(result, destination)

def android_vector() -> None:
    """Translate source transforms and path bytes exactly; never retrace geometry."""
    svg = ET.parse(ROOT / "remotif-icon.svg").getroot()
    rect, path = list(svg)
    assert rect.tag.endswith("rect") and path.tag.endswith("path")
    transform = re.fullmatch(r"translate\(([-\d.]+) ([-\d.]+)\) scale\(([-\d.]+)\) translate\(([-\d.]+) ([-\d.]+)\)", path.attrib["transform"])
    assert transform, "Unsupported source transform"
    tx, ty, scale, ox, oy = transform.groups()
    assert svg.attrib["viewBox"] == "0 0 512 512" and path.attrib["fill-rule"] == "evenodd"
    text = f'''<?xml version="1.0" encoding="utf-8"?>
<!-- Generated from brand/remotif-icon.svg by brand/generate.py. -->
<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="108dp" android:height="108dp"
    android:viewportWidth="512" android:viewportHeight="512">
    <path android:fillColor="{rect.attrib['fill']}" android:pathData="M0,0 H512 V512 H0 Z" />
    <group android:translateX="{tx}" android:translateY="{ty}">
        <group android:scaleX="{scale}" android:scaleY="{scale}">
            <group android:translateX="{ox}" android:translateY="{oy}">
                <path android:fillColor="{path.attrib['fill']}" android:fillType="evenOdd"
                    android:pathData="{path.attrib['d']}" />
            </group>
        </group>
    </group>
</vector>
'''
    (REPO / "launcher/app/src/main/res/drawable/ic_remotif.xml").write_text(text, encoding="utf-8")

def android_mark_vector() -> None:
    """The bare amber mark for design `image` widgets (`src: "brand:mark"`); same exact rules."""
    svg = ET.parse(ROOT / "remotif-mark.svg").getroot()
    (path,) = list(svg)
    transform = re.fullmatch(r"translate\(([-\d.]+) ([-\d.]+)\) scale\(([-\d.]+)\) translate\(([-\d.]+) ([-\d.]+)\)", path.attrib["transform"])
    assert transform, "Unsupported source transform"
    tx, ty, scale, ox, oy = transform.groups()
    assert svg.attrib["viewBox"] == "0 0 512 512" and path.attrib["fill-rule"] == "evenodd"
    text = f'''<?xml version="1.0" encoding="utf-8"?>
<!-- Generated from brand/remotif-mark.svg by brand/generate.py. -->
<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="512dp" android:height="512dp"
    android:viewportWidth="512" android:viewportHeight="512">
    <group android:translateX="{tx}" android:translateY="{ty}">
        <group android:scaleX="{scale}" android:scaleY="{scale}">
            <group android:translateX="{ox}" android:translateY="{oy}">
                <path android:fillColor="{path.attrib['fill']}" android:fillType="evenOdd"
                    android:pathData="{path.attrib['d']}" />
            </group>
        </group>
    </group>
</vector>
'''
    (REPO / "launcher/app/src/main/res/drawable/brand_mark.xml").write_text(text, encoding="utf-8")

def main() -> None:
    expected = json.loads((ROOT / "approved-sha256.json").read_text())
    for name, digest in expected.items():
        assert hashlib.sha256((ROOT/name).read_bytes()).hexdigest() == digest, name
    for alias, master in ALIASES.items():
        shutil.copyfile(ROOT/master, ROOT/alias)
    icons = REPO / "editor/crates/tvapp/assets/icons"
    sizes = (16, 24, 32, 48, 64, 128, 256)
    images = {n: render("remotif-icon.svg", n) for n in sizes}
    images[256].save(icons/"remotif.ico", sizes=[(n,n) for n in sizes],
                     append_images=[images[n] for n in sizes if n != 256])
    for n in (32, 48, 64, 128, 256, 512):
        save(render("remotif-icon.svg", n), icons/"linux"/f"{n}.png")
    save(images[256], icons/"remotif.png")
    mac = {n: render("remotif-icon.svg", n) for n in (16,32,64,128,256,512,1024)}
    for n, image in mac.items():
        save(image, icons/"mac"/f"{n}.png")
    mac[1024].save(icons/"remotif.icns", append_images=list(mac.values()))
    # Outlined Outfit SemiBold; no font loading or substitutions.
    save(render("remotif-wordmark-dark.svg", 420), icons/"wordmark.png")
    save(render("remotif-mark.svg", 128), icons/"mark.png")
    launcher = REPO/"launcher/app/src/main/res"
    for density,n in {"mdpi":48,"hdpi":72,"xhdpi":96,"xxhdpi":144,"xxxhdpi":192}.items():
        save(render("remotif-icon.svg", n), launcher/f"mipmap-{density}"/"ic_launcher.png")
    android_vector()
    android_mark_vector()
    for folder in ("drawable-nodpi", "drawable-xhdpi"):
        canvas(320,180,280,launcher/folder/"banner.png")
    canvas(1280,320,980,REPO/"docs/images/wordmark.png")
    canvas(1280,640,920,REPO/"docs/images/social.png")
    save(render("remotif-icon.svg",512),ROOT/"icon.png")
    save(render("remotif-wordmark-dark.svg",1600),ROOT/"wordmark.png")
    shutil.copyfile(icons/"remotif.ico", ROOT/"favicon.ico")

if __name__ == "__main__":
    main()
