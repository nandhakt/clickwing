// Phase 0, decision 4: the C library's low-level path, which keeps no ref map:
// ad_get_tree_exact (tree with bounds, no refs) + ad_find_exact (handle) + ad_execute_action.
// Usage: raw <runs>   (run with AGENT_DESKTOP_HOME set to a scratch folder)
#include "agent_desktop.h"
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
  printf("%-28s n=%d  min %.1f  median %.1f  max %.1f ms\n", what, n, v[0], v[n / 2], v[n - 1]);
}
static void fail(const char *what) {
  fprintf(stderr, "%s failed: code %d: %s | %s\n", what, ad_last_error_code(),
          ad_last_error_message() ? ad_last_error_message() : "",
          ad_last_error_details() ? ad_last_error_details() : "");
  exit(1);
}

int main(int argc, char **argv) {
  int runs = argc > 1 ? atoi(argv[1]) : 20;
  if (runs < 1 || runs > 1000 || ad_init(AD_ABI_VERSION_MAJOR) != 0) return 2;
  AdAdapter *a = ad_adapter_create();
  if (!a) fail("ad_adapter_create");

  double *tree_ms = calloc(runs, sizeof(double)), *find_ms = calloc(runs, sizeof(double)),
         *act_ms = calloc(runs, sizeof(double)), *win_ms = calloc(runs, sizeof(double));
  for (int i = 0; i < runs; i++) {
    double t = now_ms();
    AdExactWindowList *wins = NULL;
    if (ad_list_windows_exact(a, "FixtureApp", false, &wins) != 0 || ad_exact_window_list_count(wins) == 0)
      fail("ad_list_windows_exact");
    const AdExactWindowInfo *win = ad_exact_window_list_get(wins, 0);
    win_ms[i] = now_ms() - t;

    AdTreeOptions opts = {.max_depth = 10, .include_bounds = true, .interactive_only = true,
                          .compact = true, .surface = AD_SNAPSHOT_SURFACE_WINDOW};
    AdNodeTree tree = {0};
    t = now_ms();
    if (ad_get_tree_exact(a, win, &opts, &tree) != 0) fail("ad_get_tree_exact");
    tree_ms[i] = now_ms() - t;
    if (i == 0) {
      printf("tree: %u nodes\n", tree.count);
      for (uint32_t n = 0; n < tree.count; n++) {
        AdNode *x = &tree.nodes[n];
        printf("  %-10s %-14s bounds:%s states:", x->content.role ? x->content.role : "",
               x->content.name ? x->content.name : "", x->presentation.has_bounds ? "yes" : "no");
        for (uint32_t s = 0; s < x->presentation.state_count; s++) printf(" %s", x->presentation.states[s]);
        printf("%s\n", x->content.value ? " (has a value)" : "");
      }
    }
    ad_free_tree(&tree);

    AdFindQuery q = {0};
    q.control.version = AD_FIND_QUERY_VERSION;
    q.control.selection.kind = AD_FIND_SELECTION_KIND_STRICT;
    q.control.timeout_ms = 3000;
    q.filter.identity.role = "button";
    q.filter.identity.name = "Save";
    q.filter.exact = true;
    AdNativeHandle h = {0};
    t = now_ms();
    if (ad_find_exact(a, win, &q, &h) != 0) fail("ad_find_exact");
    find_ms[i] = now_ms() - t;

    AdAction act = {0};
    act.kind = AD_ACTION_KIND_CLICK;
    AdActionResult res = {0};
    t = now_ms();
    if (ad_execute_action(a, &h, &act, &res) != 0) fail("ad_execute_action");
    act_ms[i] = now_ms() - t;
    if (i == 0) printf("first action details: %s\n", res.details_json ? res.details_json : "(none)");
    ad_free_action_result(&res);
    ad_free_handle(a, &h);
    ad_exact_window_list_free(wins);
  }
  report("list windows (raw)", win_ms, runs);
  report("tree with bounds (raw)", tree_ms, runs);
  report("find Save (raw)", find_ms, runs);
  report("click by handle (raw)", act_ms, runs);
  ad_adapter_destroy(a);
  return 0;
}
