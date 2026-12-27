// Regression checks for distinguishing a real empty value from a failed AX read.
// The adapter is included here only for its pure response translation function.
#import "automation.m"
#include <assert.h>
#include <stdio.h>
int main(void) {
    @autoreleasepool {
        for (NSString *kind in @[@"Edit",@"ComboBox",@"CheckBox",@"Radio",@"Tab",@"Text",@"ListItem"]) {
            NSDictionary *description=@{@"target":@{@"kind":kind},@"label":@"not a value"};
            for (NSNumber *error in @[@(kAXErrorCannotComplete),@(kAXErrorAttributeUnsupported),
                                      @(kAXErrorNoValue),@(kAXErrorInvalidUIElement)]) {
                NSDictionary *reply=observation(71,description,error.intValue,nil);
                assert(reply[@"error"] && !reply[@"value"]);
            }
            assert(observation(71,description,kAXErrorSuccess,NSNull.null)[@"error"]);
            assert(observation(71,description,kAXErrorSuccess,nil)[@"error"]);
            assert([observation(71,description,kAXErrorSuccess,@"")[@"value"] isEqual:@""]);
            assert([observation(71,description,kAXErrorSuccess,@"abc")[@"value"] isEqual:@"abc"]);
            assert([observation(71,description,kAXErrorSuccess,@0)[@"value"] isEqual:@"0"]);
        }
        NSString *tooLong=[@"" stringByPaddingToLength:3000 withString:@"长" startingAtIndex:0];
        NSDictionary *desc=@{@"target":@{@"kind":@"Text"}};
        assert([observation(71,desc,kAXErrorSuccess,tooLong)[@"error"] isEqual:@"RESULT_TOO_LARGE"]);
        puts("PASS AX: typed read, empty vs failed, numeric value and byte limit");
    }
    return 0;
}
