#include <stdio.h>
#include <xkbcommon/xkbcommon.h>
int main(void) {
  struct xkb_context *ctx = xkb_context_new(0);
  struct xkb_rule_names names = {.layout = "th", .variant = "basic"};
  struct xkb_keymap *m = xkb_keymap_new_from_names(ctx, &names, 0);
  if (!m)
    return 1;
  for (int k = 9; k <= 61; k++)
    for (int level = 0; level < 2; level++) {
      const xkb_keysym_t *s;
      if (xkb_keymap_key_get_syms_by_level(m, k, 0, level, &s) == 1) {
        int c = xkb_keysym_to_utf32(*s);
        if (c >= 3585 && c <= 3675)
          printf("%d %s %d\n", c, xkb_keymap_key_get_name(m, k), level);
      }
    }
}
