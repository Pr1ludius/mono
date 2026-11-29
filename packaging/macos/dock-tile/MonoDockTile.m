// MonoDockTile — Mono's Dock tile plug-in (macOS): the light icon in the Dock while macOS is
// light, also while Mono is quit.
//
// The Dock loads Mono.app/Contents/PlugIns/MonoDockTile.docktileplugin (named by the
// NSDockTilePlugIn key in Mono's Info.plist) into a helper process of its own and hands it
// Mono's Dock tile whenever Mono is in the Dock, running or not. The bundle's own icon is the
// dark one (MonoDark.icns). While macOS is light, and the macOS 26+ icon style is not a dark
// one, the plug-in draws Mono.icns (from Mono's Resources) on the tile. Otherwise it leaves
// the tile to the bundle's own (dark) icon, except where Mono.app carries the custom icon Mono
// gives itself (the light one in light mode, for Stage Manager and Finder, taken off in dark
// mode when Mono next runs), or is a copy that gets one: then it draws the dark MonoDark.icns
// itself. A custom icon someone else put on Mono.app is left to the Dock, as Mono leaves it.
// Same rules as `wants_dark_icon` / `app_icon` / `bundle_icon` in src/desktop.rs, which does
// this from inside Mono while it runs. No polling: the system tells the plug-in when its look
// changes. The plug-in only reads; it never writes to Mono.app.
//
// Both .icns files keep their names from Mono 0.1.0 (whose bundle icon was the light one): for
// a moment after an update the Dock still runs the plug-in it loaded before, which looks them
// up by these names.
//
// Built by build.sh next to this file (clang from the Command Line Tools is enough).

#import <AppKit/AppKit.h>
#import <sys/xattr.h>
#import <unistd.h>

// Unique within the Dock's helper, which can host several apps' plug-ins in one process.
@interface MonoDockTilePlugIn_app_mono_calendar : NSObject <NSDockTilePlugIn>
@end

static NSString *const kInterfaceStyleKey = @"AppleInterfaceStyle";      // "Dark" or unset
static NSString *const kIconThemeKey = @"AppleIconAppearanceTheme";       // macOS 26+: "RegularDark", "ClearLight", …
static void *kDefaultsContext = &kDefaultsContext;

// The marks Mono leaves with its own custom icon (src/desktop.rs, `bundle_icon`: LIGHT_MARK,
// OLD_DARK_MARK, PENDING_MARK). Keep the names the same there and here.
static const char *const kLightIconMark = "app.mono.calendar.light-icon";     // on "Icon\r"
static const char *const kOldDarkIconMark = "app.mono.calendar.dark-icon";    // on "Icon\r", Mono 0.1.0
static const char *const kIconPendingMark = "app.mono.calendar.icon-pending"; // on Mono.app, during a write

/// Does the file or folder carry this extended attribute?
static BOOL HasMark(NSString *path, const char *name) {
    return getxattr(path.fileSystemRepresentation, name, NULL, 0, 0, XATTR_NOFOLLOW) >= 0;
}

/// A string from the user's global preferences (NSGlobalDomain). The plug-in runs inside the
/// Dock's helper, so it reads "any application" rather than its own (or the host's) domain.
static NSString *GlobalString(NSString *key) {
    id value = CFBridgingRelease(CFPreferencesCopyAppValue((__bridge CFStringRef)key, kCFPreferencesAnyApplication));
    return [value isKindOfClass:[NSString class]] ? value : nil;
}

/// Dark mode, or a dark icon style (macOS 26+).
static BOOL WantsDarkIcon(void) {
    CFPreferencesAppSynchronize(kCFPreferencesAnyApplication);
    NSString *style = GlobalString(kInterfaceStyleKey);
    NSString *theme = GlobalString(kIconThemeKey);
    return (style != nil && [style caseInsensitiveCompare:@"Dark"] == NSOrderedSame) || [theme hasSuffix:@"Dark"];
}

@implementation MonoDockTilePlugIn_app_mono_calendar {
    NSDockTile *_tile;
    NSImage *_darkImage;
    NSImage *_lightImage;
    BOOL _observing;
    /// Mono.app has carried Mono's own custom icon while this plug-in ran (the light one of
    /// light mode, or the dark one Mono 0.1.0 gave itself), or light mode found it to be a
    /// copy that gets one: the Dock's own drawing of the bundle icon may still be that light
    /// one, so dark mode draws MonoDark.icns itself. Never reset: the Dock's picture can stay
    /// stale for as long as it keeps the tile.
    BOOL _monoIconSeen;
    /// What the tile shows: -1 not drawn yet, 0 the bundle's icon, 1 the dark icon drawn by
    /// the plug-in, 2 the light icon.
    NSInteger _shown;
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
    _shown = -1;
    if (dockTile == nil) {
        _darkImage = nil;
        _lightImage = nil;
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

/// <name>.icns: the plug-in's own Resources if it has one, else the containing app's
/// (Mono.app/Contents/Resources).
- (NSImage *)icns:(NSString *)name {
    NSString *path = [[NSBundle bundleForClass:[self class]] pathForResource:name ofType:@"icns"];
    if (path == nil) {
        path = [[self appPath] stringByAppendingFormat:@"/Contents/Resources/%@.icns", name];
    }
    return [[NSImage alloc] initWithContentsOfFile:path];
}

- (NSImage *)darkImage {
    if (_darkImage == nil) {
        _darkImage = [self icns:@"MonoDark"];
    }
    return _darkImage;
}

- (NSImage *)lightImage {
    if (_lightImage == nil) {
        _lightImage = [self icns:@"Mono"];
    }
    return _lightImage;
}

/// Finder's "Icon\r" file in the bundle: where a custom icon of Mono.app lives.
- (NSString *)customIconPath {
    return [[self appPath] stringByAppendingPathComponent:@"Icon\r"];
}

/// Does Mono.app carry a custom icon that Mono put there itself? Told by Mono's marks, as
/// `bundle_icon::current` in src/desktop.rs does: one without a mark is someone else's (Get
/// Info), and neither Mono nor the plug-in draws over that in dark mode. (An icon whose mark
/// is still being written counts by the announcement on Mono.app.)
- (BOOL)appHasMonosIcon {
    NSString *icon = [self customIconPath];
    if (![[NSFileManager defaultManager] fileExistsAtPath:icon]) {
        return NO;
    }
    return HasMark(icon, kLightIconMark) || HasMark(icon, kOldDarkIconMark) || HasMark([self appPath], kIconPendingMark);
}

/// Is this a copy Mono gives its light custom icon in light mode? The same test as
/// `bundle_icon::may_change` in src/desktop.rs (writable, not app-translocated, not
/// quarantined), and no custom icon of someone else on it.
- (BOOL)appGetsMonosIcon {
    NSString *app = [self appPath];
    if ([app containsString:@"/AppTranslocation/"] || access(app.fileSystemRepresentation, W_OK) != 0 || HasMark(app, "com.apple.quarantine")) {
        return NO;
    }
    return ![[NSFileManager defaultManager] fileExistsAtPath:[self customIconPath]] || [self appHasMonosIcon];
}

/// Draw the tile for the system's current look (only when that changes what it shows).
- (void)refresh {
    if (_tile == nil) {
        return;
    }
    NSImage *image = nil;
    NSInteger want = 0;
    BOOL dark = WantsDarkIcon();
    // Looked at in light mode too: the light custom icon is on the bundle then, and dark mode
    // must remember it (Mono only takes it off when it next runs). In light mode a copy that
    // gets the icon counts already, whether it is on at this moment or not: when the look
    // turns dark while Mono runs, Mono takes the icon off within milliseconds of the same
    // notification, and the plug-in must not depend on looking first.
    if (!_monoIconSeen) {
        _monoIconSeen = [self appHasMonosIcon] || (!dark && [self appGetsMonosIcon]);
    }
    if (!dark) {
        image = [self lightImage];
        want = 2;
    } else if (_monoIconSeen) {
        // Dark: the bundle's own icon, unless the Dock may still hold Mono's light custom one.
        image = [self darkImage];
        want = 1;
    }
    if (image == nil) {
        // Also when an .icns can't be read: the bundle's icon rather than an empty tile.
        want = 0;
    }
    if (want == _shown) {
        return;
    }
    _shown = want;
    if (image != nil) {
        NSSize size = _tile.size;
        if (size.width < 1 || size.height < 1) {
            size = NSMakeSize(128, 128);
        }
        // The .icns has the standard icon margins, so filling the tile matches the Dock's own
        // drawing of the bundle icon (and Mono's setApplicationIconImage: while it runs).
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

- (void)lookChanged:(id)sender {
    // Notifications and defaults changes can arrive on any thread; AppKit wants the main one.
    dispatch_async(dispatch_get_main_queue(), ^{
        [self refresh];
    });
}

- (void)startObserving {
    if (_observing) {
        return;
    }
    _observing = YES;
    // Light / dark / auto. Delivered at once although the helper is never the active app.
    [[NSDistributedNotificationCenter defaultCenter] addObserver:self
                                                        selector:@selector(lookChanged:)
                                                            name:@"AppleInterfaceThemeChangedNotification"
                                                          object:nil
                                              suspensionBehavior:NSNotificationSuspensionBehaviorDeliverImmediately];
    // macOS 26+: "Icon & widget style" changed (posted by AppKit; never on older systems).
    [[[NSWorkspace sharedWorkspace] notificationCenter] addObserver:self
                                                           selector:@selector(lookChanged:)
                                                               name:@"NSWorkspaceIconAppearanceConfigurationDidChangeNotification"
                                                             object:nil];
    // And the two preferences themselves: key-value observing of NSUserDefaults also reports
    // changes made by other processes (System Settings), whichever notification they post.
    NSUserDefaults *defaults = [NSUserDefaults standardUserDefaults];
    [defaults addObserver:self forKeyPath:kInterfaceStyleKey options:0 context:kDefaultsContext];
    [defaults addObserver:self forKeyPath:kIconThemeKey options:0 context:kDefaultsContext];
}

- (void)stopObserving {
    if (!_observing) {
        return;
    }
    _observing = NO;
    [[NSDistributedNotificationCenter defaultCenter] removeObserver:self];
    [[[NSWorkspace sharedWorkspace] notificationCenter] removeObserver:self];
    NSUserDefaults *defaults = [NSUserDefaults standardUserDefaults];
    [defaults removeObserver:self forKeyPath:kInterfaceStyleKey context:kDefaultsContext];
    [defaults removeObserver:self forKeyPath:kIconThemeKey context:kDefaultsContext];
}

- (void)observeValueForKeyPath:(NSString *)keyPath ofObject:(id)object change:(NSDictionary<NSKeyValueChangeKey, id> *)change context:(void *)context {
    if (context == kDefaultsContext) {
        [self lookChanged:object];
    } else {
        [super observeValueForKeyPath:keyPath ofObject:object change:change context:context];
    }
}

@end
