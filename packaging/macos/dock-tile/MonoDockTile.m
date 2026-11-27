// MonoDockTile — Mono's Dock tile plug-in (macOS): the dark icon in the Dock, also while Mono
// is quit.
//
// The Dock loads Mono.app/Contents/PlugIns/MonoDockTile.docktileplugin (named by the
// NSDockTilePlugIn key in Mono's Info.plist) into a helper process of its own and hands it
// Mono's Dock tile whenever Mono is in the Dock, running or not. While macOS is dark, or the
// macOS 26+ icon style is a dark one, the plug-in draws MonoDark.icns (from Mono's Resources)
// on the tile. Otherwise it leaves the tile to the bundle's own (light) icon, except while
// Mono.app carries its dark custom icon (Mono gives its bundle one in dark mode, for Stage
// Manager and Finder, and takes it off in light mode when it next runs): then it draws the
// light Mono.icns itself. Same rule as `wants_dark_icon` / `app_icon` in src/desktop.rs, which
// does this from inside Mono while it runs. No polling: the system tells the plug-in when its
// look changes.
//
// Built by build.sh next to this file (clang from the Command Line Tools is enough).

#import <AppKit/AppKit.h>

// Unique within the Dock's helper, which can host several apps' plug-ins in one process.
@interface MonoDockTilePlugIn_app_mono_calendar : NSObject <NSDockTilePlugIn>
@end

static NSString *const kInterfaceStyleKey = @"AppleInterfaceStyle";      // "Dark" or unset
static NSString *const kIconThemeKey = @"AppleIconAppearanceTheme";       // macOS 26+: "RegularDark", "ClearLight", …
static void *kDefaultsContext = &kDefaultsContext;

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
    /// Mono.app has carried a custom icon while this plug-in ran: the Dock's own drawing of
    /// the bundle icon may still be the dark one, so light mode draws Mono.icns itself.
    BOOL _sawCustomIcon;
    /// What the tile shows: -1 not drawn yet, 0 the bundle's icon, 1 the dark icon, 2 the
    /// light icon drawn by the plug-in.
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

/// Does Mono.app carry a custom icon (Finder's "Icon\r" file in the bundle)?
- (BOOL)appHasCustomIcon {
    return [[NSFileManager defaultManager] fileExistsAtPath:[[self appPath] stringByAppendingPathComponent:@"Icon\r"]];
}

/// Draw the tile for the system's current look (only when that changes what it shows).
- (void)refresh {
    if (_tile == nil) {
        return;
    }
    NSImage *image = nil;
    NSInteger want = 0;
    if (WantsDarkIcon()) {
        image = [self darkImage];
        want = 1;
    } else {
        // Light: the bundle's icon, unless Mono.app has (had) its dark custom icon on.
        _sawCustomIcon = _sawCustomIcon || [self appHasCustomIcon];
        if (_sawCustomIcon) {
            image = [self lightImage];
            want = 2;
        }
    }
    if (image == nil) {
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
