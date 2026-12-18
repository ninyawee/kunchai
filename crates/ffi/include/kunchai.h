/* C ABI of kunchai, the Thai phonetic input method. Written by hand to match
 * crates/ffi/src/lib.rs; crates/ffi/tests/header.rs checks the two agree.
 *
 * An engine is made once and shared by every session; a session is one text
 * field. Every function accepts null pointers (it then does nothing and
 * returns false, 0 or an empty string) and never lets a Rust panic unwind into
 * C. A panic during a session call marks that session dead: it then composes
 * nothing and consumes no key, so keys reach the application as typed.
 *
 * Strings are UTF-8, not NUL-terminated, owned by the object they were read
 * from, and valid until the next call that changes that object or frees it.
 * ptr is NULL when len is 0.
 *
 * Not thread-safe: call everything from one thread, as fcitx5 does. */
#ifndef KUNCHAI_H
#define KUNCHAI_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define KUNCHAI_ABI_VERSION 4u

/* Rows on one page of candidates: the session's page size. */
#define KUNCHAI_PAGE_SIZE 6

/* Key codes for kunchai_session_key. */
#define KUNCHAI_KEY_CHAR 0        /* a printable character, given as codepoint */
#define KUNCHAI_KEY_SPACE 1
#define KUNCHAI_KEY_ENTER 2
#define KUNCHAI_KEY_SHIFT_ENTER 3
#define KUNCHAI_KEY_BACKSPACE 4
#define KUNCHAI_KEY_ESCAPE 5
#define KUNCHAI_KEY_TAB 6
#define KUNCHAI_KEY_SHIFT_TAB 7
#define KUNCHAI_KEY_UP 8
#define KUNCHAI_KEY_DOWN 9
#define KUNCHAI_KEY_LEFT 10
#define KUNCHAI_KEY_RIGHT 11
#define KUNCHAI_KEY_HOME 12
#define KUNCHAI_KEY_END 13
#define KUNCHAI_KEY_DELETE 14
#define KUNCHAI_KEY_PAGE_UP 15
#define KUNCHAI_KEY_PAGE_DOWN 16
#define KUNCHAI_KEY_CHORD 17      /* any key with Ctrl, Alt or Super held */
#define KUNCHAI_KEY_OTHER 18      /* a key that types nothing, e.g. F1 */

typedef struct KunchaiEngine KunchaiEngine;
typedef struct KunchaiSession KunchaiSession;

typedef struct KunchaiStr {
    const uint8_t *ptr;
    size_t len;
} KunchaiStr;

/* KUNCHAI_ABI_VERSION of the library linked in. */
uint32_t kunchai_abi_version(void);

/* Makes the engine. lexicon_path names lexicon.bin; when NULL or empty the
 * library uses $KUNCHAI_LEXICON, else the first kunchai/lexicon.bin under
 * data_dir and then under each of $XDG_DATA_DIRS. data_dir stands in for
 * $XDG_DATA_HOME (default ~/.local/share) and holds kunchai/memory.tsv, the
 * user's memory, which is loaded here. With $KUNCHAI_ENGINE=toy the toy engine
 * is used instead of the lexicon. If the lexicon cannot be loaded the engine
 * still works and offers only the raw Latin; kunchai_engine_lexicon_error
 * says why. Returns NULL only if building it panicked. */
KunchaiEngine *kunchai_engine_new(const char *lexicon_path, const char *data_dir);

/* The toy engine of kunchai_core::toy, a dozen words, for tests. data_dir as
 * for kunchai_engine_new. */
KunchaiEngine *kunchai_engine_new_toy(const char *data_dir);

/* Saves memory if it changed, then frees. Free every session first. */
void kunchai_engine_free(KunchaiEngine *engine);

/* Why the lexicon could not be loaded; empty if it loaded or the toy engine is
 * used. Fixed at creation. */
KunchaiStr kunchai_engine_lexicon_error(const KunchaiEngine *engine);

/* The lexicon loaded: its path, word count and load time. Empty when none
 * was. Fixed at creation. */
KunchaiStr kunchai_engine_lexicon_info(const KunchaiEngine *engine);

/* Why memory.tsv could not be used as it was (unreadable or damaged; it is
 * then moved aside, never overwritten); empty if it could. Fixed at creation. */
KunchaiStr kunchai_engine_memory_error(const KunchaiEngine *engine);

/* Writes memory.tsv if the engine learned something since it was loaded or
 * last saved; otherwise returns at once. Atomic (temporary file beside it,
 * then rename) without waiting for the disk; a symlink is followed and the
 * file keeps its permissions. Picks another process saved meanwhile are kept.
 * Returns false on failure, and also when the save worked but first had to
 * move aside a file another process left that could not be fully read;
 * kunchai_engine_save_error then says why, naming the file. */
bool kunchai_engine_save_memory(KunchaiEngine *engine);

/* Why the last kunchai_engine_save_memory failed, the first time that failure
 * happens; empty after a success and when the failure repeats the one reported
 * before, so a caller that logs it logs each failure once. */
KunchaiStr kunchai_engine_save_error(const KunchaiEngine *engine);

/* A session with an empty buffer. Returns NULL only if building it panicked. */
KunchaiSession *kunchai_session_new(void);
void kunchai_session_free(KunchaiSession *session);

/* Applies one key; codepoint is read only for KUNCHAI_KEY_CHAR. Returns true
 * when the key was consumed. Afterwards kunchai_session_commit holds any text
 * to commit: commit it first, then, if the key was not consumed, pass the key
 * on to the application. A printable key that ends a composition comes back
 * consumed, with its character at the end of the commit, so the two reach the
 * application as one string. */
bool kunchai_session_key(KunchaiSession *session, KunchaiEngine *engine,
                         uint32_t key, uint32_t codepoint);

/* Commits row `row` of the current page, as a mouse click does. Returns true
 * when something was committed (read it with kunchai_session_commit). */
bool kunchai_session_select(KunchaiSession *session, KunchaiEngine *engine,
                            size_t row);

/* Whether this session's picks teach the engine; true for a new session. A shell
 * turns it off for a field that asks for no personalized learning; the
 * session then composes and commits as before and its picks are not
 * remembered. Kept across kunchai_session_reset. */
void kunchai_session_set_learning(KunchaiSession *session, bool learning);

/* Discards the buffer and the left context; commits nothing. */
void kunchai_session_reset(KunchaiSession *session);

/* True once a panic has disabled this session. */
bool kunchai_session_is_dead(const KunchaiSession *session);

/* Text to commit from the last key or select; empty when none. */
KunchaiStr kunchai_session_commit(const KunchaiSession *session);

/* What to show after the last call. */
bool kunchai_session_is_composing(const KunchaiSession *session);
KunchaiStr kunchai_session_preedit(const KunchaiSession *session);
size_t kunchai_session_row_count(const KunchaiSession *session);
KunchaiStr kunchai_session_row_text(const KunchaiSession *session, size_t row);
/* True for the row that commits the Latin as typed. */
bool kunchai_session_row_is_raw(const KunchaiSession *session, size_t row);
/* The highlighted row of the page; 0 when there are no rows. */
size_t kunchai_session_highlight(const KunchaiSession *session);
bool kunchai_session_has_prev_page(const KunchaiSession *session);
bool kunchai_session_has_next_page(const KunchaiSession *session);
/* True while the digits 1 to 6 pick rows of the page: the highlight has been
 * moved since the buffer last changed. False while typing, when a digit is a
 * tone, and when not composing. Show row numbers only while it is true. */
bool kunchai_session_is_choosing(const KunchaiSession *session);

#ifdef __cplusplus
}
#endif

#endif /* KUNCHAI_H */
