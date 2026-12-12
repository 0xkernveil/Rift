"""Finder layout for dmgbuild. Coordinates are in points from the top left."""

format = "UDZO"
files = ["dist/Rift.app"]
symlinks = {"Applications": "/Applications"}
icon = "dist/Rift.app/Contents/Resources/Rift.icns"
background = "dist/installer.png"
window_rect = ((160, 140), (660, 390))
icon_locations = {"Rift.app": (168, 251), "Applications": (492, 251)}
icon_size = 108
text_size = 14
