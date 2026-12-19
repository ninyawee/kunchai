#include "kunchai.h"
#include <stdio.h>
void put(KunchaiStr s) {
  if (s.len)
    fwrite(s.ptr, 1, s.len, stdout);
  putchar('\t');
}
int main(int argc, char **argv) {
  if (argc != 4)
    return 1;
  KunchaiEngine *e = kunchai_engine_new(argv[1], argv[3]);
  KunchaiSession *s = kunchai_session_new();
  if (!e || !s || !kunchai_engine_lexicon_info(e).len)
    return 2;
  for (char *c = argv[2]; *c; c++) {
    int k = *c == ' ' ? 1 : *c == '<' ? 4 : *c == '~' ? 6 : 0;
    kunchai_session_key(s, e, k, k ? 0 : *c);
    printf("%c\t", *c);
    put(kunchai_session_preedit(s));
    put(kunchai_session_commit(s));
    printf("%zu\t", kunchai_session_highlight(s));
    for (size_t i = 0; i < kunchai_session_row_count(s); i++)
      put(kunchai_session_row_text(s, i));
    puts("");
  }
  kunchai_session_free(s);
  kunchai_engine_free(e);
}
