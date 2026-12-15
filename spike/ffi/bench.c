// Phase 0, decision 4: time agent-desktop's C library in-process against FixtureApp.
// Usage: bench <runs> <auto-wait-ms: -1 default, 0 none>
// Run through spike/ffi/run.sh, which sets AGENT_DESKTOP_HOME to a scratch folder.
#include "agent_desktop.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

static double now_ms(void) {
  struct timespec t;
  clock_gettime(CLOCK_MONOTONIC, &t);
  return t.tv_sec * 1e3 + t.tv_nsec / 1e6;
}

static int cmp(const void *a, const void *b) {
  double d = *(const double *)a - *(const double *)b;
  return (d > 0) - (d < 0);
}

static void report(const char *what, double *v, int n) {
  qsort(v, n, sizeof *v, cmp);
  printf("%-28s n=%d  min %.1f  median %.1f  p95 %.1f  max %.1f ms\n", what, n, v[0], v[n / 2],
         v[(int)(n * 0.95) < n ? (int)(n * 0.95) : n - 1], v[n - 1]);
}

// Number after "key": in a JSON string, or -1. Good enough for a flat field in one envelope.
static double field(const char *json, const char *key) {
  char pat[64];
  snprintf(pat, sizeof pat, "\"%s\":", key);
  const char *p = json ? strstr(json, pat) : NULL;
  return p ? atof(p + strlen(pat)) : -1;
}

// The ref of the element named Save: its "ref_id" follows its "name" in the same object.
static int save_ref(const char *json, char *out, size_t cap) {
  const char *p = strstr(json, "\"name\":\"Save\"");
  if (!p || !(p = strstr(p, "\"ref_id\":\""))) return 0;
  p += strlen("\"ref_id\":\"");
  size_t n = strcspn(p, "\"");
  if (n >= cap) return 0;
  memcpy(out, p, n);
  out[n] = 0;
  return 1;
}

static void fail(const char *what) {
  fprintf(stderr, "%s failed: code %d: %s\n", what, ad_last_error_code(),
          ad_last_error_message() ? ad_last_error_message() : "");
  exit(1);
}

int main(int argc, char **argv) {
  int runs = argc > 1 ? atoi(argv[1]) : 20;
  long wait_ms = argc > 2 ? atol(argv[2]) : -1;
  assert(runs > 0 && runs <= 1000);
  assert(ad_action_size() == sizeof(AdAction)); // header and library agree on the layout

  double t0 = now_ms();
  if (ad_init(AD_ABI_VERSION_MAJOR) != 0) fail("ad_init");
  AdAdapter *a = ad_adapter_create();
  if (!a) fail("ad_adapter_create");
  printf("init + adapter: %.1f ms\n", now_ms() - t0);

  char *out = NULL;
  if (ad_version(&out) == 0 && out) printf("version: %s\n", out);
  ad_free_string(out);

  double *snap = calloc(runs, sizeof *snap), *click = calloc(runs, sizeof *click),
         *lease = calloc(runs, sizeof *lease);
  char ref[128] = "";
  for (int i = 0; i < runs; i++) {
    out = NULL;
    t0 = now_ms();
    AdResult r = ad_snapshot(a, "FixtureApp", AD_SNAPSHOT_SURFACE_WINDOW, 10, true, true, &out);
    snap[i] = now_ms() - t0;
    if (r != 0 || !out) fail("ad_snapshot");
    if (i == 0) printf("first snapshot (%zu bytes): %.400s...\nhas bounds: %s\n", strlen(out), out,
                       strstr(out, "\"bounds\"") ? "yes" : "no");
    if (!save_ref(out, ref, sizeof ref)) { fprintf(stderr, "no Save button in snapshot\n"); return 1; }
    ad_free_string(out);

    AdAction act = {0};
    act.kind = AD_ACTION_KIND_CLICK;
    out = NULL;
    t0 = now_ms();
    r = ad_execute_by_ref_timeout(a, ref, &act, 0 /* headless */, wait_ms, &out);
    click[i] = now_ms() - t0;
    if (r != 0 || !out) fail("ad_execute_by_ref");
    lease[i] = field(out, "lease_hold_ms");
    if (i == 0) printf("first click: %s\n", out);
    ad_free_string(out);
  }

  // The fixture's own label is the proof that the clicks landed.
  out = NULL;
  if (ad_snapshot(a, "FixtureApp", AD_SNAPSHOT_SURFACE_WINDOW, 10, false, true, &out) == 0 && out) {
    const char *p = strstr(out, "Last: ");
    printf("fixture says: %.40s\n", p ? p : "(status label not found)");
  }
  ad_free_string(out);

  report("snapshot (in-process)", snap, runs);
  report("click (in-process)", click, runs);
  report("  of which lease_hold_ms", lease, runs);
  ad_adapter_destroy(a);
  return 0;
}
