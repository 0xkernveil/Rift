#import "Desktop.h"
#import "Dialogs.h"
#import "Keychain.h"
#import "LibraryList.h"
#import "LibraryWindow.h"

extern char *rift_request(const char *);
extern void rift_free(char *);
extern bool rift_start(uint64_t, uint64_t, const char *, const char *, const char *, const char *, uint16_t,
                       uint16_t);
extern void rift_finished(uint64_t);
extern void rift_release_pixels(void *, size_t);

static NSDictionary *request(NSDictionary *input) {
    NSMutableData *data = [[NSJSONSerialization dataWithJSONObject:input options:0 error:nil] mutableCopy];
    [data appendBytes:"" length:1];
    char *result = rift_request(data.bytes);
    NSDictionary *response = [NSJSONSerialization JSONObjectWithData:[NSData dataWithBytes:result
                                                                                    length:strlen(result)]
                                                             options:0
                                                               error:nil];
    rift_free(result);
    if (response[@"error"]) {
        alert(@"Rift", response[@"error"], @[ @"OK" ]);
        return nil;
    }
    return response;
}
static NSMenuItem *menuItem(NSMenu *m, NSString *name, SEL action, NSString *key, id target) {
    NSMenuItem *item = [m addItemWithTitle:name action:action keyEquivalent:key];
    item.target = target;
    return item;
}
static NSMenu *submenu(NSMenu *bar, NSString *title) {
    NSMenu *m = [[NSMenu alloc] initWithTitle:title];
    NSMenuItem *i = [bar addItemWithTitle:title action:nil keyEquivalent:@""];
    i.submenu = m;
    return m;
}
static BOOL sameAccount(NSDictionary *a, NSDictionary *b) {
    for (NSString *field in @[ @"host", @"port", @"username", @"domain" ])
        if (![a[field] isEqual:b[field]])
            return NO;
    return YES;
}

// Only metadata and an opaque identifier cross the JSON boundary. Commit the
// new reference before removing the old item, so failed writes can roll back.
static NSDictionary *saveProfile(NSDictionary *previous, NSDictionary *fields, NSString *password,
                                 BOOL keep) {
    NSMutableDictionary *req = [fields mutableCopy];
    req[@"op"] = @"validate";
    NSDictionary *normalized = request(req);
    if (!normalized)
        return nil;
    NSString *old = previous[@"credential_id"];
    NSString *reference = nil;
    if (keep && password.length) {
        if (![normalized[@"username"] length]) {
            alert(@"Username required", @"Enter the account for this password.", @[ @"OK" ]);
            return nil;
        }
        reference = createPassword(normalized, password);
        if (!reference)
            return nil;
    } else if (keep && old && sameAccount(previous, normalized)) {
        reference = old;
    } else if (keep) {
        alert(@"Password required", @"Enter a password for this account or turn off Remember password.",
              @[ @"OK" ]);
        return nil;
    }
    req[@"op"] = @"save";
    req[@"credential_id"] = reference ?: NSNull.null;
    NSDictionary *result = request(req);
    if (![old isEqual:reference]) {
        if (result)
            removePassword(previous, old);
        else
            removePassword(normalized, reference);
    }
    return result;
}

@interface Session : NSObject
@property RiftDesktop *desktop;
@property NSDictionary *entry;
@property NSString *fingerprint, *error;
@property BOOL connected, retry;
@property Form *pendingLogin;
@end
@implementation Session
@end

@interface RiftApp : NSObject <NSApplicationDelegate, NSTextFieldDelegate, NSWindowDelegate>
@property NSWindow *window;
@property Canvas *root, *folders;
@property NSScrollView *listScroll, *folderScroll;
@property LibraryList *list;
@property NSTextField *search;
@property Action *add, *sort, *importer, *connect, *star, *edit, *more, *clear, *emptyAction;
@property NSArray<Action *> *nav;
@property NSArray<NSDictionary *> *all;
@property NSDictionary *selected;
@property NSInteger category;
@property NSString *folder;
@property BOOL descending;
@property NSMutableDictionary<NSNumber *, Session *> *sessions;
@property uint64_t counter;
@property NSString *startupError;
@end

static RiftApp *app;
static const CGFloat Sidebar = 214;
@implementation RiftApp
- (void)menus {
    NSMenu *bar = [NSMenu new];
    NSMenu *main = submenu(bar, @"Rift");
    menuItem(main, @"About Rift", @selector(orderFrontStandardAboutPanel:), @"", NSApp);
    [main addItem:NSMenuItem.separatorItem];
    menuItem(main, @"Hide Rift", @selector(hide:), @"h", NSApp);
    menuItem(main, @"Quit Rift", @selector(terminate:), @"q", NSApp);
    NSMenu *file = submenu(bar, @"File");
    menuItem(file, @"New Connection…", @selector(create:), @"n", self);
    menuItem(file, @"Import Connections…", @selector(importConnections:), @"i", self);
    menuItem(file, @"Edit Connection…", @selector(editEntry:), @"e", self);
    [file addItem:NSMenuItem.separatorItem];
    menuItem(file, @"Close Window", @selector(performClose:), @"w", nil);
    NSMenu *edit = submenu(bar, @"Edit");
    menuItem(edit, @"Undo", @selector(undo:), @"z", nil);
    menuItem(edit, @"Redo", @selector(redo:), @"Z", nil);
    [edit addItem:NSMenuItem.separatorItem];
    menuItem(edit, @"Cut", @selector(cut:), @"x", nil);
    menuItem(edit, @"Copy", @selector(copy:), @"c", nil);
    menuItem(edit, @"Paste", @selector(paste:), @"v", nil);
    menuItem(edit, @"Select All", @selector(selectAll:), @"a", nil);
    menuItem(edit, @"Search Connections", @selector(find:), @"k", self);
    NSMenu *windows = submenu(bar, @"Window");
    menuItem(windows, @"Minimize", @selector(performMiniaturize:), @"m", nil);
    menuItem(windows, @"Connection Library", @selector(showLibrary:), @"0", self);
    NSApp.windowsMenu = windows;
    NSApp.mainMenu = bar;
}
- (BOOL)validateMenuItem:(NSMenuItem *)item {
    return !NSApp.modalWindow && (item.action != @selector(editEntry:) || _selected);
}
- (void)showLibrary:(id)sender {
    [_window makeKeyAndOrderFront:nil];
}
- (void)find:(id)sender {
    [self showLibrary:nil];
    [_window makeFirstResponder:_search];
    [_search selectText:nil];
}
- (BOOL)applicationShouldHandleReopen:(NSApplication *)sender hasVisibleWindows:(BOOL)visible {
    [self showLibrary:nil];
    return YES;
}
- (BOOL)applicationShouldTerminateAfterLastWindowClosed:(NSApplication *)sender {
    return YES;
}
- (NSRect)windowWillUseStandardFrame:(NSWindow *)window defaultFrame:(NSRect)frame {
    return window.screen ? window.screen.visibleFrame : frame;
}
- (void)applicationDidFinishLaunching:(NSNotification *)n {
    if (self.startupError.length) {
        alert(@"Could not open Rift", self.startupError, @[ @"Quit" ]);
        [NSApp terminate:nil];
        return;
    }
    [self menus];
    _sessions = [NSMutableDictionary new];
    NSRect initial = R(0, 0, 1110, 730);
    _window = [[LibraryWindow alloc]
        initWithContentRect:initial
                  styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskFullSizeContentView |
                            NSWindowStyleMaskResizable | NSWindowStyleMaskClosable |
                            NSWindowStyleMaskMiniaturizable
                    backing:NSBackingStoreBuffered
                      defer:NO];
    _window.title = @"Rift";
    _window.titlebarAppearsTransparent = YES;
    _window.titleVisibility = NSWindowTitleHidden;
    _window.titlebarSeparatorStyle = NSTitlebarSeparatorStyleNone;
    _window.movableByWindowBackground = YES;
    _window.minSize = NSMakeSize(960, 650);
    _window.backgroundColor = Ground;
    _window.releasedWhenClosed = NO;
    _window.delegate = self;
    _root = [[Canvas alloc] initWithFrame:initial];
    _window.contentView = _root;
    __weak RiftApp *a = self;
    _root.paint = ^(NSRect b) {
        [a paint:b.size];
    };
    _root.resize = ^(NSSize s) {
        [a arrange:s];
    };
    NSMutableArray *nav = [NSMutableArray new];
    for (NSInteger i = 0; i < 3; i++) {
        [nav addObject:button(_root, @[ @"All connections", @"Favorites", @"Recent" ][i],
                              @[ @"square.grid.2x2", @"star", @"clock" ][i], Nav, nil, ^{
                                  [a filter:i folder:nil];
                              })];
    }
    _nav = nav;
    _folders = [Canvas new];
    _folderScroll = scroll(_root, _folders);
    _importer = button(_root, @"Import", @"square.and.arrow.down", Nav, @"Import connections  ⌘I", ^{
        [a importConnections:nil];
    });
    _add = button(_root, @"New", @"plus", Primary, @"New connection  ⌘N", ^{
        [a create:nil];
    });
    _sort = button(_root, nil, @"arrow.up.arrow.down", Panel, @"Reverse sort order", ^{
        a.descending = !a.descending;
        [a refresh:nil];
    });
    _search = field(_root, @"", @"Search connections", NO);
    _search.delegate = self;
    _clear = button(_root, nil, @"xmark.circle.fill", Plain, @"Clear search", ^{
        a.search.stringValue = @"";
        [a refresh:nil];
    });
    _list = [LibraryList new];
    _listScroll = scroll(_root, _list);
    _list.changed = ^{
        [a selectionChanged];
    };
    _list.connect = ^{
        [a login:a.selected];
    };
    _list.context = ^(NSEvent *e) {
        [NSMenu popUpContextMenu:[a actions] withEvent:e forView:a.list];
    };
    _connect = button(_root, @"Connect", @"arrow.up.right", Primary, @"Open remote desktop  ↩", ^{
        [a login:a.selected];
    });
    _star = button(_root, nil, @"star", Panel, @"Toggle favorite", ^{
        [a toggle:nil];
    });
    _edit = button(_root, nil, @"pencil", Panel, @"Edit connection  ⌘E", ^{
        [a editEntry:nil];
    });
    _more = button(_root, nil, @"ellipsis", Panel, @"More actions", ^{
        [[a actions] popUpMenuPositioningItem:nil atLocation:NSMakePoint(0, 40) inView:a.more];
    });
    _emptyAction = button(_root, @"Import connections", @"square.and.arrow.down", Panel, nil, ^{
        [a importConnections:nil];
    });
    [_window center];
    [_window setFrameAutosaveName:@"RiftLibrary"];
    [self reload:nil];
    [_window makeFirstResponder:_list];
    [_window makeKeyAndOrderFront:nil];
    [NSApp activateIgnoringOtherApps:YES];
}
- (CGFloat)split:(NSSize)s {
    return s.width - MIN(440, MAX(332, round((s.width - Sidebar) * .425)));
}
- (void)arrange:(NSSize)s {
    CGFloat d = [self split:s], x = Sidebar + 24, w = d - x - 24, rx = d + 24, rw = s.width - rx - 24;
    for (int i = 0; i < 3; i++)
        _nav[i].frame = R(13, 141 + 40 * i, Sidebar - 26, 36);
    _folderScroll.frame = R(10, 312, Sidebar - 20, s.height - 390);
    _importer.frame = R(13, s.height - 57, Sidebar - 26, 38);
    _add.frame = R(d - 106, 43, 82, 34);
    _sort.frame = R(d - 64, 99, 40, 39);
    _search.frame = R(x + 34, 109, w - 131, 21);
    _clear.frame = R(d - 108, 103, 30, 30);
    _listScroll.frame = R(x - 4, 157, w + 8, s.height - 171);
    _list.frame =
        R(0, 0, _listScroll.contentSize.width, MAX(_listScroll.contentSize.height, _list.items.count * Row));
    _star.frame = R(s.width - 150, 221, 36, 35);
    _edit.frame = R(s.width - 105, 221, 36, 35);
    _more.frame = R(s.width - 60, 221, 36, 35);
    _connect.frame = R(rx, 344, rw, 43);
    _emptyAction.frame = R(x + (w - 202) / 2, MIN(s.height - 80, 365), 202, 40);
    _root.needsDisplay = YES;
}
- (void)paint:(NSSize)s {
    CGFloat d = [self split:s], x = Sidebar + 24, w = d - x - 24, rx = d + 24, rw = s.width - rx - 24;
    box(_root.bounds, 0, Ground);
    box(R(0, 0, Sidebar, s.height), 0, C(0x151615));
    box(R(d, 0, s.width - d, s.height), 0, C(0x131413));
    box(R(Sidebar, 0, 1, s.height), 0, Line);
    box(R(d, 0, 1, s.height), 0, Line);
    logo(26, 52, 25);
    text(@"Rift", R(60, 47, 105, 34), 24, Demi, Ink);
    text(@"LIBRARY", R(26, 111, 130, 18), 10.5, Demi, Quiet);
    text(@"FOLDERS", R(26, 282, 150, 18), 10.5, Demi, Quiet);
    if (!_folders.subviews.count)
        text(@"No folders yet", R(26, 318, 170, 24), 13, Reg, Quiet);
    box(R(20, s.height - 72, Sidebar - 40, 1), 0, Line);
    text(@"⌘ I", R(Sidebar - 49, s.height - 50, 36, 24), 12, Med, Quiet);
    NSString *title = _folder ?: @[ @"Connections", @"Favorites", @"Recent" ][_category];
    text(title, R(x, 41, w - 136, 38), 24, Demi, Ink);
    CGFloat cw =
        MIN(w - 130, ceil([title sizeWithAttributes:@{NSFontAttributeName : font(24, Demi)}].width) + 12);
    text(@(_list.items.count).stringValue, R(x + cw, 46, 43, 33), 15, Med, Quiet);
    box(R(x, 99, w - 50, 39), 9, C(0x191b19));
    strokeBox(R(x, 99, w - 50, 39), 9, _search.currentEditor ? C(0x81916f) : C(0x30322f));
    glyph(@"magnifyingglass", x + 19, 118, 14, Muted);
    if (!_search.stringValue.length)
        text(@"⌘ K", R(d - 111, 102, 36, 32), 12, Med, Quiet);
    if (!_selected) {
        NSString *empty = _search.stringValue.length ? @"No matching connections"
                          : _category == 1           ? @"No favorites yet"
                          : _category == 2           ? @"No recent sessions"
                                                     : @"Your library is empty";
        glyph(@"desktopcomputer", x + w / 2, 249, 32, Sage);
        label(empty, R(x, 285, w, 28), 18, Demi, Ink, NSTextAlignmentCenter);
        NSString *note = _search.stringValue.length ? @"Try another name, host or username."
                         : _category == 1           ? @"Star a connection to keep it here."
                         : _category == 2           ? @"Your last connections will appear here."
                                                    : @"Create a connection or import existing profiles.";
        label(note, R(x, 318, w, 26), 13, Reg, Muted, NSTextAlignmentCenter);
        landscape(R(rx, 43, rw, s.height - 86), @"Ridge");
        return;
    }
    landscape(R(rx, 43, rw, 164), _selected[@"cover"]);
    box(R(rx + 12, 177, 70, 70), 18, C(0x131413));
    box(R(rx + 17, 182, 60, 60), 14, C(0x252a22));
    strokeBox(R(rx + 17, 182, 60, 60), 14, C(0x40473a));
    glyph(@"desktopcomputer", rx + 47, 212, 27, Sage);
    text(_selected[@"name"], R(rx, 271, rw, 32), 22, Demi, Ink);
    text(address(_selected), R(rx, 304, rw, 23), 14, Reg, Muted);
    box(R(rx, 414, rw, 1), 0, Line);
    text(@"CONNECTION DETAILS", R(rx, 435, rw, 20), 10.5, Demi, Muted);
    NSArray *keys = @[ @"Protocol", @"Port", @"Username", @"Domain", @"Folder", @"Last connected" ];
    NSArray *values = @[
        @"RDP", [_selected[@"port"] stringValue],
        [_selected[@"username"] length] ? _selected[@"username"] : @"Ask on connect",
        [_selected[@"domain"] length] ? _selected[@"domain"] : @"—",
        [_selected[@"folder"] length] ? _selected[@"folder"] : @"—", when(_selected)
    ];
    CGFloat step = MIN(40, floor((s.height - 474) / 6));
    for (int i = 0; i < 6; i++) {
        CGFloat y = 466 + i * step;
        text(keys[i], R(rx, y, 109, step), 13, Reg, Muted);
        label(values[i], R(rx + 108, y, rw - 108, step), 13, Med, Ink, NSTextAlignmentRight);
    }
}
- (void)filter:(NSInteger)i folder:(NSString *)folder {
    _category = i;
    _folder = folder;
    _search.stringValue = @"";
    [_window makeFirstResponder:_list];
    [self refresh:nil];
}
- (void)reload:(NSNumber *)ident {
    _all = request(@{@"op" : @"list"})[@"entries"] ?: @[];
    NSCountedSet *groups = [NSCountedSet set];
    NSUInteger starred = 0, recent = 0;
    for (NSDictionary *item in _all) {
        if ([item[@"folder"] length])
            [groups addObject:item[@"folder"]];
        if ([item[@"favorite"] boolValue])
            starred++;
        if ([item[@"last_used"] boolValue])
            recent++;
    }
    _nav[0].count = @(_all.count).stringValue;
    _nav[1].count = @(starred).stringValue;
    _nav[2].count = @(recent).stringValue;
    if (_folder && ![groups containsObject:_folder])
        _folder = nil;
    for (NSView *v in _folders.subviews.copy)
        [v removeFromSuperview];
    __weak RiftApp *a = self;
    CGFloat y = 0;
    for (NSString *key in [groups.allObjects sortedArrayUsingSelector:@selector(localizedStandardCompare:)]) {
        Action *b = button(_folders, key, @"folder", Nav, key, ^{
            [a filter:0 folder:key];
        });
        b.count = @([groups countForObject:key]).stringValue;
        b.frame = R(3, y, Sidebar - 26, 36);
        y += 39;
    }
    _folders.frame = R(0, 0, Sidebar - 20, y);
    [self refresh:ident];
}
- (void)refresh:(NSNumber *)ident {
    NSString *q =
        [_search.stringValue stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet];
    NSMutableArray *results = [NSMutableArray new];
    for (NSDictionary *e in _all) {
        if (_folder && ![_folder isEqual:e[@"folder"]])
            continue;
        if (_category == 1 && ![e[@"favorite"] boolValue])
            continue;
        if (_category == 2 && ![e[@"last_used"] boolValue])
            continue;
        if (q.length) {
            NSString *haystack =
                [@[ e[@"name"], address(e), account(e), e[@"folder"] ] componentsJoinedByString:@" "];
            if (![haystack localizedCaseInsensitiveContainsString:q])
                continue;
        }
        [results addObject:e];
    }
    [results sortUsingComparator:^NSComparisonResult(NSDictionary *left, NSDictionary *right) {
        NSComparisonResult order =
            self.category == 2 ? [right[@"last_used"] compare:left[@"last_used"]] : NSOrderedSame;
        if (order == NSOrderedSame)
            order = [left[@"name"] localizedStandardCompare:right[@"name"]];
        return self.descending ? -order : order;
    }];
    for (NSInteger i = 0; i < 3; i++) {
        _nav[i].active = !_folder && i == _category;
        _nav[i].needsDisplay = YES;
    }
    for (Action *b in _folders.subviews) {
        b.active = [b.title isEqual:_folder];
        b.needsDisplay = YES;
    }
    _list.items = results;
    _list.chosen = 0;
    for (NSUInteger i = 0; i < results.count; i++)
        if ([results[i][@"id"] isEqual:ident]) {
            _list.chosen = i;
            break;
        }
    _clear.hidden = !_search.stringValue.length;
    _emptyAction.hidden = _all.count != 0 || _category != 0 || q.length;
    _sort.active = _descending;
    _sort.needsDisplay = YES;
    [self arrange:_root.bounds.size];
    [_list scrollRectToVisible:R(0, _list.chosen * Row, 1, Row)];
    _list.needsDisplay = YES;
    [self selectionChanged];
}
- (void)selectionChanged {
    _selected = _list.items.count ? _list.items[_list.chosen] : nil;
    for (Action *b in @[ _connect, _star, _edit, _more ])
        b.hidden = !_selected;
    _star.active = [_selected[@"favorite"] boolValue];
    _star.symbol = _star.active ? @"star.fill" : @"star";
    _star.needsDisplay = YES;
    _root.needsDisplay = YES;
}
- (void)controlTextDidChange:(NSNotification *)n {
    [self refresh:nil];
}
- (void)controlTextDidBeginEditing:(NSNotification *)n {
    _root.needsDisplay = YES;
}
- (void)controlTextDidEndEditing:(NSNotification *)n {
    _root.needsDisplay = YES;
}
- (BOOL)control:(NSControl *)control textView:(NSTextView *)editor doCommandBySelector:(SEL)action {
    if (action == @selector(insertNewline:)) {
        [self login:_selected];
        return YES;
    }
    if (action == @selector(moveDown:)) {
        [_window makeFirstResponder:_list];
        return YES;
    }
    if (action == @selector(cancelOperation:)) {
        _search.stringValue = @"";
        [self refresh:nil];
        [_window makeFirstResponder:_list];
        return YES;
    }
    return NO;
}
- (NSMenu *)actions {
    NSMenu *m = [NSMenu new];
    menuItem(m, @"Connect…", @selector(openSelected:), @"", self);
    menuItem(m, @"Edit…", @selector(editEntry:), @"", self);
    menuItem(m, _star.active ? @"Remove from Favorites" : @"Add to Favorites", @selector(toggle:), @"", self);
    if (_selected[@"credential_id"])
        menuItem(m, @"Forget Saved Password…", @selector(forgetPassword:), @"", self);
    if (_selected[@"certificate"])
        menuItem(m, @"Forget Trusted Certificate…", @selector(forgetTrust:), @"", self);
    menuItem(m, @"Copy Address", @selector(copyAddress:), @"", self);
    menuItem(m, @"Duplicate…", @selector(duplicate:), @"", self);
    [m addItem:NSMenuItem.separatorItem];
    menuItem(m, @"Delete…", @selector(remove:), @"", self);
    return m;
}
- (void)openSelected:(id)sender {
    [self login:_selected];
}
- (void)copyAddress:(id)sender {
    [NSPasteboard.generalPasteboard clearContents];
    [NSPasteboard.generalPasteboard setString:address(_selected) forType:NSPasteboardTypeString];
}
- (void)toggle:(id)sender {
    if (request(@{@"op" : @"star", @"id" : _selected[@"id"]}))
        [self reload:_selected[@"id"]];
}
- (void)forgetTrust:(id)sender {
    if (alert(@"Forget trusted certificate?", address(_selected), @[ @"Cancel", @"Forget" ]) != 1)
        return;
    if (request(@{@"op" : @"forget_certificate", @"id" : _selected[@"id"]}))
        [self reload:_selected[@"id"]];
}
- (void)forgetPassword:(id)sender {
    if (alert(@"Remove the saved password from Keychain?", address(_selected), @[ @"Cancel", @"Remove" ]) !=
        1)
        return;
    if (saveProfile(_selected, [self fieldsForEntry:_selected], nil, NO))
        [self reload:_selected[@"id"]];
}
- (NSMutableDictionary *)fieldsForEntry:(NSDictionary *)entry {
    NSMutableDictionary *fields =
        [[entry dictionaryWithValuesForKeys:@[ @"id", @"host", @"username", @"domain", @"name", @"folder" ]]
            mutableCopy];
    fields[@"port"] = [entry[@"port"] stringValue];
    return fields;
}
- (void)remove:(id)sender {
    if (alert(@"Delete connection?",
              [NSString stringWithFormat:@"Remove “%@” from this Mac’s Rift library?", _selected[@"name"]],
              @[ @"Cancel", @"Delete" ]) == 1) {
        if (request(@{@"op" : @"delete", @"id" : _selected[@"id"]})) {
            removePassword(_selected, _selected[@"credential_id"]);
            [self reload:nil];
        }
    }
}
- (void)create:(id)sender {
    [self editProfile:@{@"folder" : _folder ?: @""}];
}
- (void)editEntry:(id)sender {
    if (_selected)
        [self editProfile:_selected];
}
- (void)duplicate:(id)sender {
    NSMutableDictionary *e = _selected.mutableCopy;
    [e removeObjectsForKeys:@[ @"id", @"certificate", @"credential_id" ]];
    e[@"name"] = [e[@"name"] stringByAppendingString:@" copy"];
    [self editProfile:e];
}
- (void)editProfile:(NSDictionary *)e {
    Form *f = [[Form alloc] initWithTitle:e[@"id"] ? @"Edit connection" : @"New connection"
                                     note:@"Save a remote desktop on this Mac."
                                   action:@"Save"
                                   height:604];
    [f add:@"name" title:@"Name" value:e[@"name"] hint:@"Use the host name" frame:R(28, 139, 410, 39)];
    [f add:@"host" title:@"Host" value:e[@"host"] hint:@"Hostname or IP address" frame:R(28, 216, 300, 39)];
    [f add:@"port" title:@"Port" value:[e[@"port"] stringValue] hint:@"3389" frame:R(342, 216, 96, 39)];
    [f add:@"username"
        title:@"Username"
        value:e[@"username"]
         hint:@"Ask on connect"
        frame:R(28, 293, 225, 39)];
    [f add:@"domain" title:@"Domain" value:e[@"domain"] hint:@"Optional" frame:R(267, 293, 171, 39)];
    [f add:@"folder"
        title:@"Folder"
        value:e[@"folder"]
         hint:@"Optional folder name"
        frame:R(28, 370, 410, 39)];
    [f passwordAt:447 saved:e[@"credential_id"] != nil editing:YES];
    while ([f run:@"host"]) {
        NSMutableDictionary *req = [@{@"op" : @"save", @"id" : e[@"id"] ?: @0} mutableCopy];
        for (NSString *key in @[ @"name", @"host", @"port", @"username", @"domain", @"folder" ])
            req[key] = f.inputs[key].stringValue;
        BOOL keep = f.remember.state == NSControlStateValueOn;
        NSString *secret = f.inputs[@"password"].stringValue;
        if (secret.length && !keep) {
            if (alert(@"Save password in Keychain?", @"Passwords can only be saved in macOS Keychain.",
                      @[ @"Save in Keychain", @"Cancel" ]) != 0)
                continue;
            keep = YES;
        }
        if (!keep && e[@"credential_id"] &&
            alert(@"Remove saved password?", @"Saving will remove this profile’s password from Keychain.",
                  @[ @"Cancel", @"Remove" ]) != 1)
            continue;
        NSDictionary *res = saveProfile(e, req, secret, keep);
        if (res) {
            [self filter:0 folder:nil];
            [self reload:res[@"id"]];
            break;
        }
    }
}
- (void)importConnections:(id)sender {
    NSString *source = [@"~/Library/Application Support/com.devolutions.remotedesktopmanager/Connections.db"
        stringByExpandingTildeInPath];
    NSArray *paths = nil;
    if ([NSFileManager.defaultManager fileExistsAtPath:source]) {
        NSInteger choice = alert(@"Import connections",
                                 @"Rift found a local Remote Desktop Manager library. You can also choose "
                                 @"RDP files or a CSV export. Passwords stay in the original app.",
                                 @[ @"Remote Desktop Manager", @"Choose files…", @"Cancel" ]);
        if (choice == 0)
            paths = @[ source ];
        else if (choice != 1)
            return;
    }
    if (!paths) {
        NSOpenPanel *p = [NSOpenPanel openPanel];
        p.allowsMultipleSelection = YES;
        p.canChooseDirectories = NO;
        p.message = @"Choose .rdp, CSV, TSV or a local Remote Desktop Manager SQLite database.";
        if ([p runModal] != NSModalResponseOK)
            return;
        paths = [p.URLs valueForKey:@"path"];
    }
    NSDictionary *batch = request(@{@"op" : @"preview", @"paths" : paths});
    if (!batch)
        return;
    NSArray *profiles = batch[@"profiles"];
    NSAlert *preview = [NSAlert new];
    preview.messageText =
        [NSString stringWithFormat:@"%lu new connection%@", profiles.count, profiles.count == 1 ? @"" : @"s"];
    preview.informativeText = [NSString
        stringWithFormat:
            @"%@ duplicates · %@ skipped\nOnly connection details will be saved. Passwords are excluded.",
            batch[@"duplicates"], batch[@"skipped"]];
    if (profiles.count) {
        NSScrollView *scroller = [[NSScrollView alloc] initWithFrame:R(0, 0, 375, 180)];
        scroller.hasVerticalScroller = YES;
        scroller.drawsBackground = NO;
        NSTextView *list = [[NSTextView alloc] initWithFrame:scroller.bounds];
        list.editable = NO;
        list.drawsBackground = NO;
        list.font = font(12, Reg);
        list.textColor = Ink;
        NSMutableString *lines = [NSMutableString new];
        for (NSDictionary *e in profiles)
            [lines appendFormat:@"%@  ·  %@\n", e[@"name"], address(e)];
        list.string = lines;
        scroller.documentView = list;
        preview.accessoryView = scroller;
        [preview addButtonWithTitle:@"Import"];
        [preview addButtonWithTitle:@"Cancel"];
    } else
        [preview addButtonWithTitle:@"OK"];
    if ([preview runModal] == NSAlertFirstButtonReturn && profiles.count) {
        NSDictionary *res = request(@{@"op" : @"import"});
        if (res) {
            [self filter:0 folder:nil];
            [self reload:res[@"id"]];
        }
    }
}
- (void)login:(NSDictionary *)entry {
    if (!entry || NSApp.modalWindow)
        return;
    Form *f = [[Form alloc] initWithTitle:@"Connect to desktop"
                                     note:address(entry)
                                   action:@"Connect"
                                   height:458];
    [f add:@"username" title:@"Username" value:entry[@"username"] hint:@"Username" frame:R(28, 139, 225, 39)];
    [f add:@"domain" title:@"Domain" value:entry[@"domain"] hint:@"Optional" frame:R(267, 139, 171, 39)];
    [f passwordAt:216 saved:entry[@"credential_id"] != nil editing:NO];
    [f resolution];
    while ([f run:[f.inputs[@"username"].stringValue length] ? @"password" : @"username"]) {
        for (NSString *key in @[ @"username", @"domain" ])
            f.inputs[key].stringValue = [f.inputs[key].stringValue
                stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet];
        if (!f.inputs[@"username"].stringValue.length) {
            alert(@"Username required", @"Enter your account to connect.", @[ @"OK" ]);
            continue;
        }
        BOOL typed = f.inputs[@"password"].stringValue.length > 0;
        if (!typed) {
            if (!entry[@"credential_id"] || ![entry[@"username"] isEqual:f.inputs[@"username"].stringValue] ||
                ![entry[@"domain"] isEqual:f.inputs[@"domain"].stringValue]) {
                alert(@"Password required", @"Enter a password for this account.", @[ @"OK" ]);
                continue;
            }
            NSString *password = readPassword(entry);
            if (!password.length)
                continue;
            f.inputs[@"password"].stringValue = password;
        }
        f.saveAfterLogin = typed && f.remember.state == NSControlStateValueOn;
        [self start:entry form:f pin:nil];
        return;
    }
}
- (void)start:(NSDictionary *)entry form:(Form *)f pin:(NSString *)pin {
    NSString *user = f.inputs[@"username"].stringValue, *domain = f.inputs[@"domain"].stringValue;
    NSArray *parts = [user componentsSeparatedByString:@"\\"];
    if (parts.count == 2 && !domain.length) {
        domain = parts.firstObject;
        user = parts.lastObject;
    }
    NSInteger i = f.resolutionIndex;
    uint16_t widths[] = {1280, 1440, 1920, 2560}, heights[] = {800, 900, 1080, 1440};
    uint64_t sid = ++_counter;
    BOOL started =
        rift_start(sid, [entry[@"id"] unsignedLongLongValue], user.UTF8String, domain.UTF8String,
                   f.inputs[@"password"].stringValue.UTF8String, pin.UTF8String, widths[i], heights[i]);
    if (!started) {
        alert(@"Could not start the session", @"Check that the connection still exists and try again.",
              @[ @"OK" ]);
        return;
    }
    Session *s = [Session new];
    s.entry = entry;
    s.retry = pin != nil;
    // Release the form at sign-in unless the user requested a Keychain write.
    // In that case wait for the first authenticated frame before saving.
    if (!pin || f.saveAfterLogin)
        s.pendingLogin = f;
    else
        f.inputs[@"password"].stringValue = @"";
    s.desktop = [[RiftDesktop alloc] initWithTitle:entry[@"name"] session:sid];
    _sessions[@(sid)] = s;
    [s.desktop show];
}
- (void)event:(NSNumber *)key kind:(int)kind message:(NSString *)message {
    Session *s = _sessions[key];
    switch (kind) {
    case 0:
        if ([message isEqual:@"Signing in"] && !s.pendingLogin.saveAfterLogin) {
            s.pendingLogin.inputs[@"password"].stringValue = @"";
            s.pendingLogin = nil;
        }
        [s.desktop setStatus:message];
        break;
    case 1:
        s.fingerprint = message;
        break;
    case 2:
        s.error = message;
        break;
    case 3: {
        rift_finished(key.unsignedLongLongValue);
        [_sessions removeObjectForKey:key];
        [s.desktop finish:s.error];
        if (s.fingerprint) {
            if (s.retry || s.entry[@"certificate"] || !s.pendingLogin) {
                alert(@"Certificate changed",
                      @"The certificate differs from the one you trusted. No sign-in was attempted. Verify "
                      @"the change with your administrator before using More → Forget Trusted Certificate.",
                      @[ @"OK" ]);
                break;
            }
            NSString *fp = s.fingerprint;
            if (fp.length == 64)
                fp = [NSString
                    stringWithFormat:@"%@\n%@", [fp substringToIndex:32], [fp substringFromIndex:32]];
            NSString *body = [NSString
                stringWithFormat:@"macOS could not verify %@. Confirm this SHA-256 fingerprint with your "
                                 @"administrator before trusting it for this connection.\n\n%@",
                                 address(s.entry), fp];
            NSInteger choice =
                alert(@"Verify server identity", body, @[ @"Cancel", @"Trust Once", @"Trust and Remember" ]);
            if (choice == 1 || choice == 2) {
                for (NSDictionary *entry in _all) {
                    if ([entry[@"id"] isEqual:s.entry[@"id"]] && [address(entry) isEqual:address(s.entry)]) {
                        if (choice == 2) {
                            if (!request(@{
                                    @"op" : @"trust",
                                    @"id" : entry[@"id"],
                                    @"host" : entry[@"host"],
                                    @"port" : entry[@"port"],
                                    @"fingerprint" : s.fingerprint
                                }))
                                return;
                            [self reload:_selected[@"id"]];
                        }
                        [self start:entry form:s.pendingLogin pin:s.fingerprint];
                        return;
                    }
                }
                alert(@"Connection changed", @"Reopen the connection to check the new address.", @[ @"OK" ]);
            }
        }
        break;
    }
    }
}
- (void)display:(NSNumber *)key frame:(NSData *)data width:(uint16_t)width height:(uint16_t)height {
    Session *s = _sessions[key];
    if (!s)
        return;
    [s.desktop frame:data width:width height:height];
    if (!s.connected) {
        s.connected = YES;
        for (NSDictionary *e in _all)
            if ([e[@"id"] isEqual:s.entry[@"id"]] && [address(e) isEqual:address(s.entry)]) {
                Form *f = s.pendingLogin;
                if (f.saveAfterLogin && sameAccount(e, s.entry) &&
                    [e[@"credential_id"] ?: @"" isEqual:s.entry[@"credential_id"] ?: @""]) {
                    NSMutableDictionary *fields = [self fieldsForEntry:e];
                    fields[@"username"] = f.inputs[@"username"].stringValue;
                    fields[@"domain"] = f.inputs[@"domain"].stringValue;
                    saveProfile(e, fields, f.inputs[@"password"].stringValue, YES);
                }
                if (request(@{@"op" : @"connected", @"id" : e[@"id"]}))
                    [self reload:_selected[@"id"]];
                break;
            }
        s.pendingLogin.inputs[@"password"].stringValue = @"";
        s.pendingLogin = nil;
    }
}
@end

// Bounded, latest-frame mailbox. A slow main queue must never retain a
// backlog of entire remote desktops. Pixel storage belongs to Rust.
@interface Pixels : NSObject
@property NSData *data;
@property uint16_t width, height;
@end
@implementation Pixels
@end
static NSMutableDictionary<NSNumber *, Pixels *> *pending;
void rift_pixels(uint64_t sid, uint16_t width, uint16_t height, void *bytes, size_t len) {
    @autoreleasepool {
        NSNumber *key = @(sid);
        Pixels *p = [Pixels new];
        p.width = width;
        p.height = height;
        p.data = [[NSData alloc] initWithBytesNoCopy:bytes
                                              length:len
                                         deallocator:^(void *b, NSUInteger n) {
                                             rift_release_pixels(b, n);
                                         }];
        @synchronized(pending) {
            BOOL queued = pending[key] != nil;
            pending[key] = p;
            if (queued)
                return;
        }
        dispatch_async(dispatch_get_main_queue(), ^{
            Pixels *latest;
            @synchronized(pending) {
                latest = pending[key];
                [pending removeObjectForKey:key];
            }
            [app display:key frame:latest.data width:latest.width height:latest.height];
        });
    }
}
void rift_event(uint64_t sid, uint8_t kind, const char *message) {
    @autoreleasepool {
        NSString *s = [NSString stringWithUTF8String:message];
        dispatch_async(dispatch_get_main_queue(), ^{
            [app event:@(sid) kind:kind message:s];
        });
    }
}
void rift_run(const char *error) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
        NSApp.appearance = [NSAppearance appearanceNamed:NSAppearanceNameDarkAqua];
        pending = [NSMutableDictionary new];
        app = [RiftApp new];
        app.startupError = [NSString stringWithUTF8String:error];
        NSApp.delegate = app;
        [NSApp run];
    }
}
