#import <AppKit/AppKit.h>
#include <stdbool.h>
#include <stdint.h>

// Main-thread interface. Retain the controller until the engine disconnects.
@interface RiftDesktop : NSObject
- (instancetype)initWithTitle:(NSString *)title session:(uint64_t)ident;
- (void)show;
- (void)setStatus:(NSString *)status;
- (void)frame:(NSData *)rgba width:(uint16_t)width height:(uint16_t)height;
- (void)finish:(NSString *)error; // nil for a normal disconnect
- (void)close;
@end

extern void rift_key(uint64_t session, uint8_t scancode, bool extended, bool down);
extern void rift_move(uint64_t session, uint16_t x, uint16_t y);
extern void rift_button(uint64_t session, uint8_t button, bool down, uint16_t x, uint16_t y);
extern void rift_wheel(uint64_t session, int16_t delta, uint16_t x, uint16_t y);
extern void rift_disconnect(uint64_t session);
