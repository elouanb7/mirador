# The window of Mirador's disk image, for dmgbuild (scripts/release/disk-image.sh passes the
# paths with -D): Mirador on the left, Applications on the right, an arrow between them on a light
# background (apps/macos/Resources/DiskImage, drawn by disk-image-background.py: the positions
# below are its). No toolbar, no sidebar; Mirador's icon on the volume. No `hide_extensions`: it
# writes Finder information on the app, which its signature then refuses (codesign --strict);
# Finder hides « .app » anyway.
# `defines` comes from dmgbuild.
import os.path

application = defines["app"]  # noqa: F821
app_name = os.path.basename(application)

format = "UDZO"
files = [application]
symlinks = {"Applications": "/Applications"}
icon = defines["icon"]  # noqa: F821
background = defines["background"]  # noqa: F821

window_rect = ((200, 140), (660, 400))
default_view = "icon-view"
show_status_bar = False
show_tab_view = False
show_toolbar = False
show_pathbar = False
show_sidebar = False
show_icon_preview = False
include_icon_view_settings = True
include_list_view_settings = False

icon_size = 128
text_size = 13
label_pos = "bottom"
icon_locations = {app_name: (170, 190), "Applications": (490, 190)}
