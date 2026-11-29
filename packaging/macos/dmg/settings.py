# The layout of Mono's disk image (Mono-macOS.dmg), read by dmgbuild; build.sh runs it:
#   python -m dmgbuild -s settings.py -D app=<Mono.app> -D background=<.tiff> -D icon=<.icns> Mono out.dmg
# dmgbuild copies the files into a new HFS+ image and writes the folder's .DS_Store itself, the
# file where Finder keeps a window's size, view and icon places. Finder is never started.
#
# All sizes and places are in points, measured from the top left of the window's content.
# background.html has the same numbers for the tiles it draws under the icons and the light
# shelves the names lie on: change them together, then run render.sh.

app = defines.get("app", "Mono.app")  # noqa: F821 (dmgbuild provides `defines`)
background = defines.get("background", "background.tiff")  # noqa: F821
# The disk's own icon (desktop, Finder's sidebar, the window's title): dmgbuild copies it to
# .VolumeIcon.icns and marks the disk as having a custom icon.
icon = defines.get("icon")  # noqa: F821

# The same kind of image as before: HFS+, zlib (every macOS that runs Mono opens it).
format = "UDZO"
compression_level = 9
filesystem = "HFS+"

# Mono.app is copied with ditto and must stay exactly as built: no custom icon, no "hide the
# extension" flag, nothing added. Any of these changes the bundle next to its signature, and
# macOS then calls a downloaded Mono damaged. build.sh compares the copy with the original.
files = [(app, "Mono.app")]
symlinks = {"Applications": "/Applications"}

# The Finder window: 660 x 400 of content under a 28-point title bar. The size below is the
# whole window, title bar included (Finder stores the window's frame), and the picture is that
# size too, so a taller or shorter title bar never shows an edge of it.
WINDOW = (660, 428)
window_rect = ((200, 120), WINDOW)
default_view = "icon-view"
show_toolbar = False
show_sidebar = False
show_status_bar = False
show_pathbar = False
show_tab_view = False
include_icon_view_settings = True
include_list_view_settings = False

# Icons where they are put, not on a grid; names under them.
arrange_by = None
grid_offset = (0, 0)
grid_spacing = 100
scroll_position = (0, 0)
label_pos = "bottom"
show_icon_preview = False
show_item_info = False
icon_size = 128
text_size = 13

# The centre of each icon. Finder puts the name's line about icon_size / 2 + 19 points below it
# (83 for these icons): that is the middle of the light shelf background.html draws in each tile.
icon_locations = {
    "Mono.app": (190, 204),
    "Applications": (470, 204),
}

# The image's own files, which Finder normally hides. People who have it show hidden files
# (Cmd-Shift-.) would get their icons wherever Finder likes, on top of the picture; with places
# far below the window they get a window that scrolls instead. Nobody else sees a difference.
HIDDEN_Y = 760
icon_locations.update({
    ".background.tiff": (190, HIDDEN_Y),
    ".VolumeIcon.icns": (330, HIDDEN_Y),
    ".DS_Store": (470, HIDDEN_Y),
})
