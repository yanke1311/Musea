#import <AppKit/AppKit.h>

#include <QWindow>

void integrateMacTitleBar(QWindow& window) {
    auto* view = reinterpret_cast<NSView*>(window.winId());
    view.window.titleVisibility = NSWindowTitleHidden;
    view.window.tabbingMode = NSWindowTabbingModeDisallowed;
}
