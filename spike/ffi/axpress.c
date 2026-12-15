// Phase 0, decision 4: how long does a raw AXPress on FixtureApp's Save button take,
// with no driver involved? Tells the driver's lease time apart from the app's own.
// Usage: axpress <pid> <runs>
#include <ApplicationServices/ApplicationServices.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

static double now_ms(void) {
  struct timespec t;
  clock_gettime(CLOCK_MONOTONIC, &t);
  return t.tv_sec * 1e3 + t.tv_nsec / 1e6;
}

static AXUIElementRef find(AXUIElementRef el, CFStringRef title, int depth) {
  CFTypeRef v = NULL;
  if (AXUIElementCopyAttributeValue(el, kAXTitleAttribute, &v) == kAXErrorSuccess && v) {
    Boolean hit = CFGetTypeID(v) == CFStringGetTypeID() && CFEqual(v, title);
    CFRelease(v);
    if (hit) return CFRetain(el);
  }
  CFArrayRef kids = NULL;
  if (depth > 12 || AXUIElementCopyAttributeValue(el, kAXChildrenAttribute, (CFTypeRef *)&kids) != kAXErrorSuccess || !kids)
    return NULL;
  AXUIElementRef found = NULL;
  for (CFIndex i = 0; !found && i < CFArrayGetCount(kids); i++)
    found = find(CFArrayGetValueAtIndex(kids, i), title, depth + 1);
  CFRelease(kids);
  return found;
}

int main(int argc, char **argv) {
  if (argc < 3) return 2;
  AXUIElementRef app = AXUIElementCreateApplication(atoi(argv[1]));
  AXUIElementRef save = find(app, CFSTR("Save"), 0);
  if (!save) { fprintf(stderr, "Save not found\n"); return 1; }
  for (int i = 0; i < atoi(argv[2]); i++) {
    double t = now_ms();
    AXError e = AXUIElementPerformAction(save, kAXPressAction);
    printf("raw AXPress: %.1f ms (error %d)\n", now_ms() - t, (int)e);
  }
  return 0;
}
