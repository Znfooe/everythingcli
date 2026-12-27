// Native macOS bridge for the app selected by the user. No scripting, keyboard
// hooks or simulated pointer clicks. We only traverse the target's AX windows.
// https://developer.apple.com/documentation/applicationservices/axuielement_h
#import <AppKit/AppKit.h>
#include <unistd.h>
#include <string.h>
#include <stdlib.h>
#import <ApplicationServices/ApplicationServices.h>

static NSDictionary *failure(NSString *code) { return @{@"error": code}; }
static NSString *stringOrEmpty(id v) {
    return [v isKindOfClass:NSString.class] ? v : @"";
}
static NSString *resolved(NSURL *url) {
    return url.URLByResolvingSymlinksInPath.URLByStandardizingPath.path;
}
static BOOL matches(NSRunningApplication *app, NSDictionary *req) {
    return app && !app.terminated && app.processIdentifier != getpid() &&
        [resolved(app.bundleURL) isEqualToString:req[@"path"]] &&
        [resolved(app.executableURL) isEqualToString:req[@"binary"]];
}

static NSDictionary *launchApp(NSDictionary *req) {
    NSURL *url = [NSURL fileURLWithPath:req[@"path"] isDirectory:YES];
    NSWorkspaceOpenConfiguration *config = NSWorkspaceOpenConfiguration.configuration;
    config.activates = YES;
    config.addsToRecentItems = NO;
    dispatch_semaphore_t done = dispatch_semaphore_create(0);
    __block NSRunningApplication *launched;
    [NSWorkspace.sharedWorkspace openApplicationAtURL:url configuration:config
        completionHandler:^(NSRunningApplication *app, NSError *error) {
            launched = error ? nil : app;
            dispatch_semaphore_signal(done);
        }];
    // NSWorkspace may deliver a completion via a run loop in a console client.
    NSDate *end = [NSDate dateWithTimeIntervalSinceNow:15];
    while (dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 25*NSEC_PER_MSEC))) {
        if ([end timeIntervalSinceNow] < 0) return failure(@"LAUNCH_FAILED");
        if (NSThread.isMainThread) {
            [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.025]];
        }
    }
    return matches(launched, req) ? @{@"pid":@(launched.processIdentifier)} : failure(@"LAUNCH_FAILED");
}

static id attr(AXUIElementRef e, NSString *name) {
    CFTypeRef value = NULL;
    AXError result = AXUIElementCopyAttributeValue(e, (__bridge CFStringRef)name, &value);
    return result == kAXErrorSuccess ? CFBridgingRelease(value) : nil;
}
static BOOL yes(id v) { return [v isKindOfClass:NSNumber.class] && [v boolValue]; }
static BOOL settable(AXUIElementRef el, NSString *key) {
    Boolean flag = false;
    return AXUIElementIsAttributeSettable(el,(__bridge CFStringRef)key,&flag)==kAXErrorSuccess && flag;
}
static BOOL belongs(AXUIElementRef e, pid_t pid) {
    pid_t owner = 0;
    return AXUIElementGetPid(e,&owner)==kAXErrorSuccess && owner==pid;
}
static BOOL concealed(AXUIElementRef e) {
    return [stringOrEmpty(attr(e,@"AXSubrole")) isEqualToString:@"AXSecureTextField"] ||
        yes(attr(e,@"AXProtectedContent")) || yes(attr(e,@"AXHidden"));
}
static CGRect bounds(AXUIElementRef e) {
    id pt=attr(e,@"AXPosition"), sz=attr(e,@"AXSize");
    CGRect r = CGRectZero;
    if (!pt || !sz || CFGetTypeID((__bridge CFTypeRef)pt)!=AXValueGetTypeID() ||
        CFGetTypeID((__bridge CFTypeRef)sz)!=AXValueGetTypeID() ||
        !AXValueGetValue((__bridge AXValueRef)pt,kAXValueCGPointType,&r.origin) ||
        !AXValueGetValue((__bridge AXValueRef)sz,kAXValueCGSizeType,&r.size)) return CGRectNull;
    return r;
}

// Return captions, never editable values, in the discovery response.
static NSDictionary *describe(AXUIElementRef e, CGRect windowRect) {
    NSString *role=stringOrEmpty(attr(e,@"AXRole"));
    NSDictionary *types=@{@"AXTextField":@"Edit", @"AXTextArea":@"Edit", @"AXComboBox":@"ComboBox",
        @"AXButton":@"Button", @"AXStaticText":@"Text", @"AXCheckBox":@"CheckBox",
        @"AXLink":@"Link", @"AXRadioButton":@"Radio", @"AXMenuItem":@"MenuItem",
        @"AXTab":@"Tab", @"AXRow":@"ListItem", @"AXPopUpButton":@"Button"};
    NSString *kind=types[role];
    if (!kind || [attr(e,@"AXEnabled") isEqual:@NO]) return nil;
    CGRect rect=bounds(e);
    if (CGRectIsEmpty(rect) || !CGRectIntersectsRect(rect,windowRect)) return nil;
    NSString *identifier=stringOrEmpty(attr(e,@"AXIdentifier"));
    NSString *label=stringOrEmpty(attr(e,@"AXTitle"));
    if (!label.length) label=stringOrEmpty(attr(e,@"AXDescription"));
    if (!label.length && [kind isEqual:@"Text"]) label=stringOrEmpty(attr(e,@"AXValue"));
    if ((!identifier.length && !label.length) ||
        [identifier lengthOfBytesUsingEncoding:NSUTF8StringEncoding] > 1024 ||
        [label lengthOfBytesUsingEncoding:NSUTF8StringEncoding] > 1024) return nil;
    BOOL edit=([kind isEqual:@"Edit"] || [kind isEqual:@"ComboBox"]);
    BOOL write=edit && settable(e,@"AXValue");
    BOOL click=NO;
    if (!edit && ![kind isEqual:@"Text"]) {
        CFArrayRef names=NULL;
        if (AXUIElementCopyActionNames(e,&names)==kAXErrorSuccess) {
            NSArray *actions=CFBridgingRelease(names);
            click=[actions containsObject:@"AXPress"];
        }
    }
    NSString *name=(identifier.length && !click) ? @"" : label;
    NSDictionary *target=@{@"id":identifier,@"name":name,@"class":role,@"kind":kind};
    return @{@"target":target,@"label":label.length ? label : identifier,@"caption":label,
             @"writable":@(write),@"clickable":@(click),@"unique":@YES};
}

// Only roles without a state value are read by caption. A failed AXValue
// request must never look like a change to an empty string or a placeholder.
static NSDictionary *observation(pid_t pid, NSDictionary *info, AXError status, id value) {
    NSString *kind=info[@"target"][@"kind"];
    NSString *text=nil;
    if (status==kAXErrorCannotComplete) return failure(@"WINDOW_BUSY");
    if (status==kAXErrorInvalidUIElement) return failure(@"CONTROL_CHANGED");
    if (status==kAXErrorAPIDisabled) return failure(@"ACCESSIBILITY_REQUIRED");
    if (status!=kAXErrorSuccess) return failure(@"CONTROL_UNSUPPORTED");
    if ([@[@"Button",@"Link",@"MenuItem"] containsObject:kind]) {
        text=stringOrEmpty(info[@"caption"]);
        if (!text.length) return failure(@"CONTROL_UNSUPPORTED");
    } else if ([value isKindOfClass:NSString.class]) {
        text=value; // The empty string is a legitimate observed value.
    } else if ([value isKindOfClass:NSNumber.class]) {
        text=[value stringValue];
    } else {
        return failure(@"CONTROL_UNSUPPORTED");
    }
    if ([text lengthOfBytesUsingEncoding:NSUTF8StringEncoding]>8192) return failure(@"RESULT_TOO_LARGE");
    return @{@"pid":@(pid),@"value":text};
}

static NSDictionary *perform(NSDictionary *req, NSRunningApplication *app, AXUIElementRef element,
                             AXUIElementRef window) {
    pid_t pid=app.processIdentifier;
    if (!matches(app,req) || !belongs(element,pid) || !belongs(window,pid) ||
        app.hidden || yes(attr(window,@"AXMinimized")) || concealed(element)) return failure(@"CONTROL_CHANGED");
    NSDictionary *info=describe(element,bounds(window));
    if (![info[@"target"] isEqual:req[@"target"]]) return failure(@"CONTROL_CHANGED");
    NSString *op=req[@"op"];
    if ([op isEqual:@"read"] || [op isEqual:@"changed"]) {
        if ([@[@"Button",@"Link",@"MenuItem"] containsObject:info[@"target"][@"kind"]]) {
            return observation(pid,info,kAXErrorSuccess,nil);
        }
        CFTypeRef raw=NULL;
        AXError status=AXUIElementCopyAttributeValue(element,CFSTR("AXValue"),&raw);
        id value=raw ? CFBridgingRelease(raw) : nil;
        return observation(pid,info,status,value);
    }
    if ([op isEqual:@"click"] && yes(info[@"clickable"])) {
        AXError r=AXUIElementPerformAction(element,CFSTR("AXPress"));
        return r==kAXErrorSuccess ? @{@"pid":@(pid)} : failure(@"CONTROL_UNSUPPORTED");
    }
    if ([@[@"text",@"input",@"output"] containsObject:op] && yes(info[@"writable"])) {
        NSString *text=stringOrEmpty(req[@"value"]);
        if (!text.length || AXUIElementSetAttributeValue(element, CFSTR("AXValue"),
            (__bridge CFStringRef)text)!=kAXErrorSuccess) return failure(@"CONTROL_UNSUPPORTED");
        if (![attr(element,@"AXValue") isEqual:text]) return failure(@"VALUE_MISMATCH");
        return @{@"pid":@(pid)};
    }
    return failure(@"CONTROL_UNSUPPORTED");
}

static NSDictionary *resolve(NSDictionary *req) {
    NSString *op=req[@"op"];
    if ([op isEqual:@"launch"]) return launchApp(req);
    if (!AXIsProcessTrusted()) return failure(@"ACCESSIBILITY_REQUIRED");
    NSNumber *bound=[req[@"pid"] isKindOfClass:NSNumber.class] ? req[@"pid"] : nil;
    BOOL hasApp=NO, hidden=NO, hasWindow=NO;
    NSMutableArray *records=[NSMutableArray array];
    NSCountedSet *targets=[NSCountedSet set];
    NSTimeInterval deadline=NSProcessInfo.processInfo.systemUptime+10;
    NSUInteger count=0;
    for (NSRunningApplication *app in NSWorkspace.sharedWorkspace.runningApplications) {
        pid_t pid=app.processIdentifier;
        if ((bound && bound.intValue!=pid) || !matches(app,req)) continue;
        hasApp=YES;
        if (app.hidden) { hidden=YES; continue; }
        AXUIElementRef root=AXUIElementCreateApplication(pid);
        if (!root) continue;
        AXUIElementSetMessagingTimeout(root,1);
        NSArray *windows=attr(root,@"AXWindows");
        CFRelease(root);
        if (![windows isKindOfClass:NSArray.class]) continue;
        for (id owner in windows) {
            if (CFGetTypeID((__bridge CFTypeRef)owner)!=AXUIElementGetTypeID()) continue;
            AXUIElementRef win=(__bridge AXUIElementRef)owner;
            if (!belongs(win,pid)) continue;
            if (yes(attr(win,@"AXMinimized"))) { hidden=YES; continue; }
            CGRect frame=bounds(win);
            if (CGRectIsEmpty(frame)) continue;
            hasWindow=YES;
            NSMutableSet *seen=[NSMutableSet set];
            NSMutableArray *stack=[NSMutableArray arrayWithObject:owner];
            while (stack.count) {
                if (++count > 6000) return failure(@"TOO_MANY_CONTROLS");
                if (NSProcessInfo.processInfo.systemUptime>deadline) return failure(@"WINDOW_BUSY");
                id node=stack.lastObject;
                [stack removeLastObject];
                if (CFGetTypeID((__bridge CFTypeRef)node)!=AXUIElementGetTypeID() ||
                    [seen containsObject:node]) continue;
                [seen addObject:node];
                AXUIElementRef el=(__bridge AXUIElementRef)node;
                if (!belongs(el,pid) || concealed(el)) continue;
                NSDictionary *info=describe(el,frame);
                if (info) {
                    if (records.count>=512) return failure(@"TOO_MANY_CONTROLS");
                    [targets addObject:info[@"target"]];
                    [records addObject:@{@"control":info,@"el":node,@"window":owner,@"app":app}];
                }
                NSArray *children=attr(el,@"AXChildren");
                if (![children isKindOfClass:NSArray.class]) continue;
                if (children.count+stack.count>6000) return failure(@"TOO_MANY_CONTROLS");
                for (id child in children.reverseObjectEnumerator) [stack addObject:child];
            }
        }
    }
    if (bound && !hasApp) return failure(@"INSTANCE_CHANGED");
    if (!hasWindow) return failure(hidden ? @"WINDOW_MINIMIZED" : @"WINDOW_NOT_FOUND");
    if ([op isEqual:@"inspect"]) {
        NSMutableArray *controls=[NSMutableArray array];
        for (NSDictionary *record in records) {
            NSMutableDictionary *control=[record[@"control"] mutableCopy];
            control[@"unique"]=@([targets countForObject:control[@"target"]]==1);
            [controls addObject:control];
        }
        return @{@"controls":controls};
    }
    if ([op isEqual:@"capture"]) {
        CGEventRef mouse=CGEventCreate(NULL);
        if (!mouse) return failure(@"NOT_TARGET");
        CGPoint point=CGEventGetLocation(mouse);
        CFRelease(mouse);
        // The system-wide hit test identifies the frontmost element. No values
        // or attributes outside the already inspected windows are read.
        AXUIElementRef system=AXUIElementCreateSystemWide(), hit=NULL;
        AXError result=AXUIElementCopyElementAtPosition(system,point.x,point.y,&hit);
        CFRelease(system);
        if (result!=kAXErrorSuccess || !hit) return failure(@"NOT_TARGET");
        id found=CFBridgingRelease(hit);
        for (NSDictionary *record in records) {
            if (![found isEqual:record[@"el"]] || !matches(record[@"app"],req)) continue;
            NSDictionary *control=record[@"control"];
            if ([targets countForObject:control[@"target"]]!=1) return failure(@"CONTROL_AMBIGUOUS");
            return @{@"control":control};
        }
        return failure(@"NOT_TARGET");
    }
    if (![req[@"target"] isKindOfClass:NSDictionary.class]) return failure(@"CONTROL_UNSUPPORTED");
    if ([targets countForObject:req[@"target"]]>1) return failure(@"CONTROL_AMBIGUOUS");
    for (NSDictionary *record in records) {
        if (![record[@"control"][@"target"] isEqual:req[@"target"]]) continue;
        return perform(req,record[@"app"],(__bridge AXUIElementRef)record[@"el"],
                       (__bridge AXUIElementRef)record[@"window"]);
    }
    return failure(@"CONTROL_MISSING");
}

char *ec_apple(const char *json) {
    @autoreleasepool {
        @try {
            if (!json) return NULL;
            NSData *data=[NSData dataWithBytes:json length:strlen(json)];
            NSDictionary *request=[NSJSONSerialization JSONObjectWithData:data options:0 error:NULL];
            if (![request isKindOfClass:NSDictionary.class]) return NULL;
            NSData *reply=[NSJSONSerialization dataWithJSONObject:resolve(request) options:0 error:NULL];
            if (!reply) return NULL;
            char *copy=malloc(reply.length+1);
            if (!copy) return NULL;
            memcpy(copy,reply.bytes,reply.length);
            copy[reply.length]=0;
            return copy;
        } @catch (NSException *exception) { return NULL; }
    }
}
void ec_release(char *result) { free(result); }
