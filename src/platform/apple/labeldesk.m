// Plain AppKit sample. No IPC, CLI, AppleScript or special automation API.
#import <AppKit/AppKit.h>

static void identify(NSControl *view, NSString *key, NSString *caption) {
    view.identifier=key;
    view.accessibilityIdentifier=key;
    view.accessibilityLabel=caption;
}

static NSColor *ink(void) {
    return [NSColor colorWithSRGBRed:0.035 green:0.28 blue:0.19 alpha:1];
}

static NSData *render(NSString *label) {
    NSBitmapImageRep *image=[[NSBitmapImageRep alloc] initWithBitmapDataPlanes:NULL
        pixelsWide:1000 pixelsHigh:320 bitsPerSample:8 samplesPerPixel:4
        hasAlpha:YES isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace
        bytesPerRow:0 bitsPerPixel:0];
    NSGraphicsContext *context=[NSGraphicsContext graphicsContextWithBitmapImageRep:image];
    if (!context) return nil;
    [NSGraphicsContext saveGraphicsState];
    NSGraphicsContext.currentContext=context;
    [[NSColor colorWithSRGBRed:0.87 green:0.96 blue:0.90 alpha:1] setFill];
    NSRectFill(NSMakeRect(0,0,1000,320));
    [ink() setFill];
    [[NSBezierPath bezierPathWithRoundedRect:NSMakeRect(44,52,12,216) xRadius:6 yRadius:6] fill];
    CGFloat size=88;
    NSDictionary *style;
    NSSize measured;
    do {
        style=@{ NSFontAttributeName:[NSFont systemFontOfSize:size weight:NSFontWeightSemibold],
                 NSForegroundColorAttributeName:ink() };
        measured=[label sizeWithAttributes:style];
        size-=1;
    } while (measured.width>846 && size>=12);
    [label drawAtPoint:NSMakePoint(96,(320-measured.height)/2) withAttributes:style];
    [NSGraphicsContext restoreGraphicsState];
    return [image representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
}

@interface LabelEditor : NSObject <NSApplicationDelegate>
@property(strong) NSWindow *window;
@property(strong) NSTextField *label;
@property(strong) NSTextField *path;
@property(strong) NSTextField *status;
@end

@implementation LabelEditor
- (BOOL)applicationShouldTerminateAfterLastWindowClosed:(NSApplication *)app { return YES; }

- (NSTextField *)field:(NSString *)key caption:(NSString *)caption y:(CGFloat)y {
    NSTextField *title=[NSTextField labelWithString:caption];
    title.frame=NSMakeRect(28,y+39,500,21);
    [self.window.contentView addSubview:title];
    NSTextField *edit=[[NSTextField alloc] initWithFrame:NSMakeRect(28,y,504,30)];
    edit.font=[NSFont systemFontOfSize:16];
    edit.usesSingleLineMode=YES;
    identify(edit,key,caption);
    [self.window.contentView addSubview:edit];
    return edit;
}

- (void)applicationDidFinishLaunching:(NSNotification *)note {
    NSMenu *menu=[[NSMenu alloc] init];
    NSMenuItem *item=[[NSMenuItem alloc] init];
    [menu addItem:item];
    NSMenu *application=[[NSMenu alloc] initWithTitle:@"LabelDesk"];
    [application addItemWithTitle:@"退出 LabelDesk" action:@selector(terminate:) keyEquivalent:@"q"];
    item.submenu=application;
    NSMenu *editing=[[NSMenu alloc] initWithTitle:@"编辑"];
    [editing addItemWithTitle:@"剪切" action:@selector(cut:) keyEquivalent:@"x"];
    [editing addItemWithTitle:@"拷贝" action:@selector(copy:) keyEquivalent:@"c"];
    [editing addItemWithTitle:@"粘贴" action:@selector(paste:) keyEquivalent:@"v"];
    [editing addItemWithTitle:@"全选" action:@selector(selectAll:) keyEquivalent:@"a"];
    [menu addItemWithTitle:@"编辑" action:NULL keyEquivalent:@""].submenu=editing;
    NSApp.mainMenu=menu;
    self.window=[[NSWindow alloc] initWithContentRect:NSMakeRect(0,0,560,310)
        styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable|NSWindowStyleMaskMiniaturizable
        backing:NSBackingStoreBuffered defer:NO];
    self.window.title=@"LabelDesk";
    self.window.releasedWhenClosed=NO;
    NSTextField *heading=[NSTextField labelWithString:@"制作一张文字标签"];
    heading.frame=NSMakeRect(28,247,504,36);
    heading.font=[NSFont systemFontOfSize:24 weight:NSFontWeightSemibold];
    [self.window.contentView addSubview:heading];
    self.label=[self field:@"101" caption:@"标签文字" y:173];
    self.label.placeholderString=@"输入 1–36 个字符";
    self.path=[self field:@"102" caption:@"输出路径" y:94];
    self.path.placeholderString=@"填写新文件的完整路径，以 .png 结尾";
    NSButton *button=[NSButton buttonWithTitle:@"导出 PNG" target:self action:@selector(exportPNG:)];
    button.frame=NSMakeRect(393,27,144,36);
    button.bezelColor=[NSColor systemGreenColor];
    identify(button,@"103",@"导出 PNG");
    [self.window.contentView addSubview:button];
    self.status=[NSTextField labelWithString:@"PNG · 1000 × 320"];
    self.status.frame=NSMakeRect(28,34,361,21);
    self.status.textColor=NSColor.secondaryLabelColor;
    [self.window.contentView addSubview:self.status];
    [self.window center];
    [self.window makeKeyAndOrderFront:nil];
    if (@available(macOS 14, *)) { [NSApp activate]; }
    else { [NSApp activateIgnoringOtherApps:YES]; }
}

- (void)exportPNG:(id)sender {
    NSString *label=self.label.stringValue, *path=self.path.stringValue;
    if (![label stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet].length ||
        [label lengthOfBytesUsingEncoding:NSUTF32LittleEndianStringEncoding] > 36*4 ||
        [label rangeOfCharacterFromSet:NSCharacterSet.controlCharacterSet].location!=NSNotFound) {
        self.status.stringValue=@"请输入 1–36 个标签字符。";
        return;
    }
    if (![path isAbsolutePath] || ![path.pathExtension.lowercaseString isEqual:@"png"]) {
        self.status.stringValue=@"请填写完整的新 PNG 文件路径。";
        return;
    }
    NSData *data=render(label);
    NSURL *url=[NSURL fileURLWithPath:path];
    self.status.stringValue=[data writeToURL:url options:NSDataWritingWithoutOverwriting error:NULL]
        ? @"导出成功 · PNG 1000 × 320" : @"未能导出，请检查目录或改用新文件名。";
}
@end

void ec_sample(void) {
    @autoreleasepool {
        NSApplication *app=NSApplication.sharedApplication;
        [app setActivationPolicy:NSApplicationActivationPolicyRegular];
        __attribute__((objc_precise_lifetime)) LabelEditor *editor=[[LabelEditor alloc] init];
        app.delegate=editor;
        [app run];
    }
}
