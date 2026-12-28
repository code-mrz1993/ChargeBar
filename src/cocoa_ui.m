#import <Cocoa/Cocoa.h>
#include <stdint.h>
#include <stdbool.h>
#include <stdio.h>
#include <string.h>

static const CGFloat kIconW = 28.0;
static const CGFloat kIconH = 16.0;
static const NSInteger kIconScale = 2;
static const NSTimeInterval kPollIntervalSec = 8.0;

enum {
    kModeBattery = 0,
    kModeBatteryLow = 1,
    kModeSlow = 2,
    kModeNormalPD = 3,
    kModeFast120 = 4,
};

typedef struct {
    int32_t pct;
    int32_t mode;
    int32_t charging;
    char status_line[256];
    char battery_line[256];
    char power_line[256];
    char adapter_line[256];
    char temp_line[256];
} ChargeSnapshot;

extern bool rust_poll_snapshot(ChargeSnapshot *out, bool full_menu);

static NSBezierPath *makeBoltPath(CGFloat cx, CGFloat cy) {
    NSBezierPath *path = [NSBezierPath bezierPath];
    [path moveToPoint:NSMakePoint(cx + 1.2, cy + 7.2)];
    [path lineToPoint:NSMakePoint(cx - 4.0, cy - 0.8)];
    [path lineToPoint:NSMakePoint(cx - 0.3, cy - 0.8)];
    [path lineToPoint:NSMakePoint(cx - 1.2, cy - 7.2)];
    [path lineToPoint:NSMakePoint(cx + 4.0, cy + 0.8)];
    [path lineToPoint:NSMakePoint(cx + 0.3, cy + 0.8)];
    [path closePath];
    path.lineJoinStyle = NSLineJoinStyleRound;
    return path;
}

static NSImage *renderBatteryIcon(int32_t pct, int32_t mode, BOOL charging) {
    @autoreleasepool {
        NSBitmapImageRep *rep = [[NSBitmapImageRep alloc]
            initWithBitmapDataPlanes:NULL
                          pixelsWide:(NSInteger)(kIconW * kIconScale)
                          pixelsHigh:(NSInteger)(kIconH * kIconScale)
                       bitsPerSample:8
                     samplesPerPixel:4
                            hasAlpha:YES
                            isPlanar:NO
                      colorSpaceName:NSCalibratedRGBColorSpace
                         bytesPerRow:0
                        bitsPerPixel:0];
        rep.size = NSMakeSize(kIconW, kIconH);

        NSGraphicsContext *ctx = [NSGraphicsContext graphicsContextWithBitmapImageRep:rep];
        [NSGraphicsContext saveGraphicsState];
        [NSGraphicsContext setCurrentContext:ctx];
        ctx.shouldAntialias = YES;

        ctx.compositingOperation = NSCompositingOperationClear;
        [NSBezierPath fillRect:NSMakeRect(0, 0, kIconW, kIconH)];
        ctx.compositingOperation = NSCompositingOperationSourceOver;

        BOOL isTemplate = (mode == kModeNormalPD || mode == kModeBattery);
        NSColor *topColor = nil;
        NSColor *bottomColor = nil;
        NSColor *trackColor = nil;
        NSColor *boltColor = nil;
        NSColor *nubBaseColor = nil;

        if (mode == kModeFast120) {
            topColor = [NSColor colorWithCalibratedRed:0.18 green:0.84 blue:0.34 alpha:1.0];
            bottomColor = [NSColor colorWithCalibratedRed:0.10 green:0.72 blue:0.25 alpha:1.0];
            trackColor = [NSColor colorWithCalibratedRed:28.0 / 255.0 green:178.0 / 255.0 blue:66.0 / 255.0 alpha:0.30];
            boltColor = [NSColor colorWithCalibratedRed:0x1f / 255.0 green:0xc2 / 255.0 blue:0x48 / 255.0 alpha:1.0];
            nubBaseColor = [NSColor colorWithCalibratedRed:28.0 / 255.0 green:178.0 / 255.0 blue:66.0 / 255.0 alpha:1.0];
        } else if (mode == kModeSlow) {
            topColor = [NSColor colorWithCalibratedRed:1.0 green:0.63 blue:0.08 alpha:1.0];
            bottomColor = [NSColor colorWithCalibratedRed:0.92 green:0.48 blue:0.0 alpha:1.0];
            trackColor = [NSColor colorWithCalibratedRed:242.0 / 255.0 green:133.0 / 255.0 blue:0.0 alpha:0.30];
            boltColor = [NSColor colorWithCalibratedRed:0xf2 / 255.0 green:0x85 / 255.0 blue:0.0 alpha:1.0];
            nubBaseColor = [NSColor colorWithCalibratedRed:242.0 / 255.0 green:133.0 / 255.0 blue:0.0 alpha:1.0];
        } else if (mode == kModeBatteryLow) {
            topColor = [NSColor colorWithCalibratedRed:1.0 green:0.27 blue:0.23 alpha:1.0];
            bottomColor = [NSColor colorWithCalibratedRed:0.91 green:0.18 blue:0.14 alpha:1.0];
            trackColor = [NSColor colorWithCalibratedRed:1.0 green:0.23 blue:0.19 alpha:0.30];
            boltColor = topColor;
            nubBaseColor = [NSColor colorWithCalibratedRed:1.0 green:0.23 blue:0.19 alpha:1.0];
        } else {
            topColor = [NSColor blackColor];
            bottomColor = [NSColor blackColor];
            trackColor = [NSColor colorWithCalibratedRed:0.0 green:0.0 blue:0.0 alpha:0.32];
            boltColor = [NSColor blackColor];
            nubBaseColor = [NSColor blackColor];
        }

        NSRect bodyRect = NSMakeRect(0.5, 1.75, 24.0, 12.5);
        NSBezierPath *bodyPath = [NSBezierPath bezierPathWithRoundedRect:bodyRect xRadius:3.8 yRadius:3.8];

        [NSGraphicsContext saveGraphicsState];
        [bodyPath addClip];

        [trackColor setFill];
        [NSBezierPath fillRect:bodyRect];

        CGFloat frac = (CGFloat)pct / 100.0;
        if (frac < 0.0) frac = 0.0;
        if (frac > 1.0) frac = 1.0;
        CGFloat fillW = bodyRect.size.width * frac;
        if (fillW > 0.0) {
            NSRect fillRect = NSMakeRect(bodyRect.origin.x, bodyRect.origin.y, fillW, bodyRect.size.height);
            if (isTemplate) {
                [[NSColor blackColor] setFill];
                [NSBezierPath fillRect:fillRect];
            } else {
                NSGradient *grad = [[NSGradient alloc] initWithStartingColor:bottomColor endingColor:topColor];
                [grad drawInRect:fillRect angle:90.0];
            }
        }
        [NSGraphicsContext restoreGraphicsState];

        NSRect nubRect = NSMakeRect(25.4, 5.9, 1.8, 4.2);
        NSBezierPath *nubPath = [NSBezierPath bezierPathWithRoundedRect:nubRect xRadius:0.9 yRadius:0.9];
        [[nubBaseColor colorWithAlphaComponent:(pct >= 99 ? 1.0 : 0.42)] setFill];
        [nubPath fill];

        if (charging) {
            CGFloat cx = bodyRect.origin.x + bodyRect.size.width / 2.0;
            CGFloat cy = bodyRect.origin.y + bodyRect.size.height / 2.0;
            NSBezierPath *bolt = makeBoltPath(cx, cy);

            ctx.compositingOperation = NSCompositingOperationClear;
            bolt.lineWidth = 2.4;
            [[NSColor blackColor] setStroke];
            [bolt stroke];
            [bolt fill];

            ctx.compositingOperation = NSCompositingOperationSourceOver;
            [boltColor setFill];
            [bolt fill];
        }

        [ctx flushGraphics];
        [NSGraphicsContext restoreGraphicsState];

        NSImage *img = [[NSImage alloc] initWithSize:NSMakeSize(kIconW, kIconH)];
        [img addRepresentation:rep];
        [img setTemplate:isTemplate];
        return img;
    }
}

static NSMenuItem *makeInfoItem(NSString *title) {
    NSMenuItem *item = [[NSMenuItem alloc] initWithTitle:title action:nil keyEquivalent:@""];
    item.enabled = NO;
    return item;
}

@interface ChargeBarController : NSObject <NSMenuDelegate>
@property (strong, nonatomic) NSStatusItem *statusItem;
@property (strong, nonatomic) NSMenu *menu;
@property (strong, nonatomic) NSMenuItem *itemStatus;
@property (strong, nonatomic) NSMenuItem *itemBattery;
@property (strong, nonatomic) NSMenuItem *itemPower;
@property (strong, nonatomic) NSMenuItem *itemAdapter;
@property (strong, nonatomic) NSMenuItem *itemTemp;
@property (strong, nonatomic) NSTimer *timer;
@property (assign, nonatomic) int32_t lastPct;
@property (assign, nonatomic) int32_t lastMode;
@property (assign, nonatomic) int32_t lastCharging;
@property (assign, nonatomic) BOOL hasRendered;
- (void)setup;
- (void)updateUI:(BOOL)updateMenu;
@end

@implementation ChargeBarController

- (void)setup {
    self.statusItem = [[NSStatusBar systemStatusBar] statusItemWithLength:NSVariableStatusItemLength];
    NSStatusBarButton *button = self.statusItem.button;
    button.imagePosition = NSImageRight;
    button.font = [NSFont monospacedDigitSystemFontOfSize:12.5 weight:NSFontWeightMedium];

    self.menu = [[NSMenu alloc] init];
    self.menu.autoenablesItems = NO;
    self.menu.delegate = self;

    self.itemStatus = makeInfoItem(@"正在读取电池状态…");
    self.itemBattery = makeInfoItem(@"电量：--");
    self.itemPower = makeInfoItem(@"电池净功率：--");
    self.itemAdapter = makeInfoItem(@"适配器：--");
    self.itemTemp = makeInfoItem(@"温度：--");

    [self.menu addItem:self.itemStatus];
    [self.menu addItem:[NSMenuItem separatorItem]];
    [self.menu addItem:self.itemBattery];
    [self.menu addItem:self.itemPower];
    [self.menu addItem:self.itemAdapter];
    [self.menu addItem:self.itemTemp];
    [self.menu addItem:[NSMenuItem separatorItem]];

    NSMenuItem *itemRefresh = [[NSMenuItem alloc] initWithTitle:@"立即刷新" action:@selector(refreshNow:) keyEquivalent:@"r"];
    itemRefresh.target = self;
    [self.menu addItem:itemRefresh];

    NSMenuItem *itemQuit = [[NSMenuItem alloc] initWithTitle:@"退出" action:@selector(quitApp:) keyEquivalent:@"q"];
    itemQuit.target = self;
    [self.menu addItem:itemQuit];

    self.statusItem.menu = self.menu;
    self.hasRendered = NO;
    self.lastPct = -1;
    self.lastMode = -1;
    self.lastCharging = -1;

    [self updateUI:YES];

    self.timer = [NSTimer timerWithTimeInterval:kPollIntervalSec
                                         target:self
                                       selector:@selector(tick:)
                                       userInfo:nil
                                        repeats:YES];
    self.timer.tolerance = 2.0;
    [[NSRunLoop mainRunLoop] addTimer:self.timer forMode:NSRunLoopCommonModes];
}

- (void)updateUI:(BOOL)updateMenu {
    @autoreleasepool {
        ChargeSnapshot snap;
        memset(&snap, 0, sizeof(snap));
        if (!rust_poll_snapshot(&snap, updateMenu)) {
            if (!self.hasRendered || self.lastMode != -99) {
                self.hasRendered = YES;
                self.lastMode = -99;
                self.statusItem.button.title = @"--% ";
            }
            if (updateMenu && snap.status_line[0] != '\0') {
                NSString *s = [NSString stringWithUTF8String:snap.status_line];
                if (s) self.itemStatus.title = s;
            }
            return;
        }

        if (!self.hasRendered ||
            snap.pct != self.lastPct ||
            snap.mode != self.lastMode ||
            snap.charging != self.lastCharging) {
            self.hasRendered = YES;
            self.lastPct = snap.pct;
            self.lastMode = snap.mode;
            self.lastCharging = snap.charging;

            NSStatusBarButton *button = self.statusItem.button;
            button.title = [NSString stringWithFormat:@"%d%%\u2009", snap.pct];
            button.image = renderBatteryIcon(snap.pct, snap.mode, snap.charging != 0);
        }

        if (updateMenu) {
            NSString *s;
            if ((s = [NSString stringWithUTF8String:snap.status_line])) self.itemStatus.title = s;
            if ((s = [NSString stringWithUTF8String:snap.battery_line])) self.itemBattery.title = s;
            if ((s = [NSString stringWithUTF8String:snap.power_line])) self.itemPower.title = s;
            if ((s = [NSString stringWithUTF8String:snap.adapter_line])) self.itemAdapter.title = s;
            if ((s = [NSString stringWithUTF8String:snap.temp_line])) self.itemTemp.title = s;
        }
    }
}

- (void)tick:(NSTimer *)timer {
    (void)timer;
    [self updateUI:NO];
}

- (void)menuWillOpen:(NSMenu *)menu {
    (void)menu;
    [self updateUI:YES];
}

- (void)refreshNow:(id)sender {
    (void)sender;
    [self updateUI:YES];
}

- (void)quitApp:(id)sender {
    (void)sender;
    [[NSApplication sharedApplication] terminate:nil];
}

@end

void cocoa_run_chargebar(void) {
    @autoreleasepool {
        fprintf(stderr, "[chargebar] started (rust-cocoa)\n");
        fflush(stderr);
        NSApplication *app = [NSApplication sharedApplication];
        [app setActivationPolicy:NSApplicationActivationPolicyAccessory];
        ChargeBarController *controller = [[ChargeBarController alloc] init];
        [controller setup];
        [app run];
    }
}
