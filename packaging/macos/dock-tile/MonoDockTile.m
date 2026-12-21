// MonoDockTile — Mono's Dock tile plug-in (macOS, Round 45): the app icon picked in Settings →
// Appearance → App icon on Mono's Dock tile, also while Mono is quit.
//
// The Dock loads Mono.app/Contents/PlugIns/MonoDockTile.docktileplugin (named by the
// NSDockTilePlugIn key in Mono's Info.plist) into a helper process of its own and hands it
// Mono's Dock tile whenever Mono is kept in the Dock, running or not. While Mono runs it puts
// the picked icon on its tile itself (`app_icon::choose` in src/desktop.rs, which also writes
// the pick here); while it is quit the Dock would show the bundle's own icon, so the plug-in
// draws the picked one: Mono.app/Contents/Resources/AppIcons/<name>.png, drawn by
// assets/icon/make_icon.py with the standard icon margins. For Mono's own icon it leaves the
// tile alone: the Dock draws the bundle's icon then, in the system's icon style.
//
// The pick: the string MonoAppIcon in Mono's preferences (app.mono.calendar), "black",
// "light", "colour", "newyear" or "night" (none for Mono's own). Mono posts the distributed
// notification app.mono.calendar.app-icon after it changes; no polling. The plug-in only
// reads; it never writes to Mono.app or to Mono's preferences.
//
// Built by build.sh next to this file (clang from the Command Line Tools is enough).
//
// (Up to 0.1.3 a plug-in of this name drew the light icon in light mode. The Dock keeps a
// plug-in it has loaded until the next login, so for a while after an update from such a
// version the Dock may run that one; it looks up Mono.icns, which no longer exists, and then
// leaves the tile to the bundle's icon.)

#import <AppKit/AppKit.h>

// Unique within the Dock's helper, which can host several apps' plug-ins in one process.
@interface MonoDockTilePlugIn_app_mono_calendar : NSObject <NSDockTilePlugIn>
@end

// The same names as `DOCK_KEY` / `DOCK_NOTE` in src/desktop.rs.
static NSString *const kAppId = @"app.mono.calendar";
static NSString *const kIconKey = @"MonoAppIcon";
static NSString *const kIconNote = @"app.mono.calendar.app-icon";

/// The picked icon's name, or nil for Mono's own. Read from Mono's preferences (the plug-in
/// runs in the Dock's helper, whose own preferences are not Mono's).
static NSString *PickedIcon(void) {
    CFPreferencesAppSynchronize((__bridge CFStringRef)kAppId);
    id value = CFBridgingRelease(CFPreferencesCopyAppValue((__bridge CFStringRef)kIconKey, (__bridge CFStringRef)kAppId));
    if (![value isKindOfClass:[NSString class]]) {
        return nil;
    }
    NSString *name = value;
    // Only a plain name: it becomes a file name below.
    NSCharacterSet *bad = [[NSCharacterSet characterSetWithCharactersInString:@"abcdefghijklmnopqrstuvwxyz"] invertedSet];
    if (name.length == 0 || name.length > 32 || [name rangeOfCharacterFromSet:bad].location != NSNotFound || [name isEqualToString:@"mono"]) {
        return nil;
    }
    return name;
}

@implementation MonoDockTilePlugIn_app_mono_calendar {
    NSDockTile *_tile;
    BOOL _observing;
    /// What the tile shows: nil the bundle's icon (or not drawn yet: _drawn NO), else the
    /// picked icon's name.
    NSString *_shown;
    BOOL _drawn;
}

- (void)dealloc {
    [self stopObserving];
}

// The Dock calls this with Mono's tile when it loads the plug-in, and with nil before it
// lets go of it.
- (void)setDockTile:(NSDockTile *)dockTile {
    if (dockTile == _tile) {
        return;
    }
    [self stopObserving];
    _tile = dockTile;
    _shown = nil;
    _drawn = NO;
    if (dockTile == nil) {
        return;
    }
    [self startObserving];
    [self refresh];
}

/// Mono.app (Mono.app/Contents/PlugIns/MonoDockTile.docktileplugin → Mono.app).
- (NSString *)appPath {
    NSString *me = [[NSBundle bundleForClass:[self class]] bundlePath];
    return [[[me stringByDeletingLastPathComponent] stringByDeletingLastPathComponent] stringByDeletingLastPathComponent];
}

/// Draw the tile for the current pick (only when that changes what it shows).
- (void)refresh {
    if (_tile == nil) {
        return;
    }
    NSString *name = PickedIcon();
    NSImage *image = nil;
    if (name != nil) {
        NSString *path = [[self appPath] stringByAppendingFormat:@"/Contents/Resources/AppIcons/%@.png", name];
        image = [[NSImage alloc] initWithContentsOfFile:path];
        if (image == nil) {
            // An icon this copy of Mono doesn't have: the bundle's own rather than an empty tile.
            name = nil;
        }
    }
    if (_drawn && ((name == nil && _shown == nil) || [name isEqualToString:_shown])) {
        return;
    }
    _drawn = YES;
    _shown = name;
    if (image != nil) {
        NSSize size = _tile.size;
        if (size.width < 1 || size.height < 1) {
            size = NSMakeSize(128, 128);
        }
        // The picture has the standard icon margins, so filling the tile matches the Dock's
        // own drawing of the bundle icon (and Mono's setApplicationIconImage: while it runs).
        NSImageView *view = [[NSImageView alloc] initWithFrame:NSMakeRect(0, 0, size.width, size.height)];
        view.image = image;
        view.imageScaling = NSImageScaleProportionallyUpOrDown;
        view.imageFrameStyle = NSImageFrameNone;
        view.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
        _tile.contentView = view;
    } else {
        // No view of its own: the Dock draws the bundle's icon (with the system's icon style).
        _tile.contentView = nil;
    }
    [_tile display];
}

- (void)pickChanged:(id)sender {
    // Notifications can arrive on any thread; AppKit wants the main one.
    dispatch_async(dispatch_get_main_queue(), ^{
        [self refresh];
    });
}

- (void)startObserving {
    if (_observing) {
        return;
    }
    _observing = YES;
    // Mono's word that the pick changed. Delivered at once although the helper is never the
    // active app.
    [[NSDistributedNotificationCenter defaultCenter] addObserver:self
                                                        selector:@selector(pickChanged:)
                                                            name:kIconNote
                                                          object:nil
                                              suspensionBehavior:NSNotificationSuspensionBehaviorDeliverImmediately];
}

- (void)stopObserving {
    if (!_observing) {
        return;
    }
    _observing = NO;
    [[NSDistributedNotificationCenter defaultCenter] removeObserver:self];
}

@end
