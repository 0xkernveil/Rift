#import "Dialogs.h"
#import <CommonCrypto/CommonDigest.h>
#import <Security/Security.h>

// Every change gets a new reference. Bind the item to the actual destination
// and account, so editing or copying a profile cannot redirect its password.
static NSMutableDictionary *keychainQuery(NSDictionary *entry, NSString *reference) {
    NSArray *identity = @[ reference, entry[@"host"], entry[@"port"], entry[@"username"], entry[@"domain"] ];
    NSData *encoded = [NSJSONSerialization dataWithJSONObject:identity options:0 error:nil];
    unsigned char hash[CC_SHA256_DIGEST_LENGTH];
    CC_SHA256(encoded.bytes, (CC_LONG)encoded.length, hash);
    NSString *account = [[NSData dataWithBytes:hash length:sizeof(hash)] base64EncodedStringWithOptions:0];
    return [@{
        (__bridge id)kSecClass : (__bridge id)kSecClassGenericPassword,
        (__bridge id)kSecAttrService : @"io.github.0xkernveil.rift.rdp",
        (__bridge id)kSecAttrAccount : account,
        (__bridge id)kSecAttrSynchronizable : @NO
    } mutableCopy];
}
static BOOL checkKeychain(OSStatus status, NSString *operation) {
    if (status == errSecSuccess)
        return YES;
    NSString *reason = CFBridgingRelease(SecCopyErrorMessageString(status, NULL));
    alert(operation, reason ?: @"Check Keychain access and try again.", @[ @"OK" ]);
    return NO;
}

static NSString *createPassword(NSDictionary *entry, NSString *password) {
    NSString *reference = [NSUUID.UUID.UUIDString stringByReplacingOccurrencesOfString:@"-" withString:@""];
    NSMutableDictionary *q = keychainQuery(entry, reference);
    q[(__bridge id)kSecAttrLabel] = [NSString stringWithFormat:@"Rift · %@", entry[@"name"]];
    q[(__bridge id)kSecValueData] = [password dataUsingEncoding:NSUTF8StringEncoding];
    OSStatus status = SecItemAdd((__bridge CFDictionaryRef)q, NULL);
    return checkKeychain(status, @"Could not save password") ? reference : nil;
}

static NSString *readPassword(NSDictionary *entry) {
    NSString *reference = entry[@"credential_id"];
    if (!reference.length)
        return nil;
    NSMutableDictionary *q = keychainQuery(entry, reference);
    q[(__bridge id)kSecReturnData] = @YES;
    q[(__bridge id)kSecMatchLimit] = (__bridge id)kSecMatchLimitOne;
    CFTypeRef result = NULL;
    OSStatus status = SecItemCopyMatching((__bridge CFDictionaryRef)q, &result);
    NSData *bytes = CFBridgingRelease(result);
    if (status == errSecItemNotFound) {
        alert(@"Password unavailable",
              @"Enter a new password or remove the saved password in Edit Connection.", @[ @"OK" ]);
        return nil;
    }
    if (!checkKeychain(status, @"Could not read the saved password"))
        return nil;
    return [[NSString alloc] initWithData:bytes encoding:NSUTF8StringEncoding];
}

static void removePassword(NSDictionary *entry, NSString *reference) {
    if (!reference.length)
        return;
    OSStatus status = SecItemDelete((__bridge CFDictionaryRef)keychainQuery(entry, reference));
    if (status != errSecItemNotFound)
        checkKeychain(status, @"The previous password may still be in Keychain");
}
