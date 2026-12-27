// In-process AppKit tests for the standalone sample; this translation unit is
// never linked into a distribution. No events or accessibility requests.
#import "labeldesk.m"
#include <assert.h>

int main(int argc, const char *argv[]) {
    @autoreleasepool {
        assert(argc==2);
        [NSApplication sharedApplication];
        LabelEditor *editor=[[LabelEditor alloc] init];
        editor.label=[NSTextField textFieldWithString:@"Sample"];
        editor.path=[NSTextField textFieldWithString:@""];
        editor.status=[NSTextField labelWithString:@""];
        NSButton *button=[NSButton buttonWithTitle:@"导出 PNG" target:editor action:@selector(exportPNG:)];
        identify(editor.label,@"101",@"标签文字");
        identify(editor.path,@"102",@"输出路径");
        identify(button,@"103",@"导出 PNG");
        assert([editor.label.accessibilityIdentifier isEqual:@"101"]);
        assert([editor.path.accessibilityIdentifier isEqual:@"102"]);
        assert([button.accessibilityIdentifier isEqual:@"103"]);
        NSString *dir=[NSString stringWithUTF8String:argv[1]];
        NSString *file=[dir stringByAppendingPathComponent:@"样品 01.png"];
        assert(![NSFileManager.defaultManager fileExistsAtPath:file]);
        editor.path.stringValue=file;
        for (NSString *invalid in @[@"  ",@"0123456789012345678901234567890123456"]) {
            editor.label.stringValue=invalid;
            [editor exportPNG:button];
            assert(![NSFileManager.defaultManager fileExistsAtPath:file]);
        }
        editor.label.stringValue=@"新标签";
        editor.path.stringValue=@"relative.png";
        [editor exportPNG:button];
        assert([editor.status.stringValue containsString:@"完整"]);
        editor.path.stringValue=file;
        [editor exportPNG:button];
        NSData *first=[NSData dataWithContentsOfFile:file];
        assert(first.length>24);
        NSBitmapImageRep *image=[NSBitmapImageRep imageRepWithData:first];
        assert(image.pixelsWide==1000 && image.pixelsHigh==320);
        editor.label.stringValue=@"Changed";
        [editor exportPNG:button];
        assert([first isEqual:[NSData dataWithContentsOfFile:file]]);
        assert(![first isEqual:render(@"Changed")]);
        puts("PASS LabelDesk: AppKit identifiers, validation, PNG dimensions, content, no overwrite");
    }
    return 0;
}
