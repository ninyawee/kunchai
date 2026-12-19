// The JNI functions of org.saacoop.kunchai.Native, one over each function of kunchai.h. They
// only convert: handles cross as jlong, text as UTF-8 byte arrays (never NewStringUTF, whose
// modified UTF-8 breaks characters outside the BMP), and every decision is the Rust
// session's. Kunchai.kt is the only caller; it owns the handles and checks they are live and
// used from one thread. The C ABI itself accepts null handles and never lets a panic out.
#include <jni.h>

#include <cstddef>
#include <cstdint>
#include <string>

#include "kunchai.h"

namespace {

KunchaiEngine *engineOf(jlong handle) {
    return reinterpret_cast<KunchaiEngine *>(static_cast<intptr_t>(handle));
}

KunchaiSession *sessionOf(jlong handle) {
    return reinterpret_cast<KunchaiSession *>(static_cast<intptr_t>(handle));
}

jlong handleOf(const void *object) {
    return static_cast<jlong>(reinterpret_cast<intptr_t>(object));
}

// A Java byte[] holding the UTF-8 bytes of s; an empty array for an empty string. Null only
// when the VM is out of memory, with an OutOfMemoryError pending.
jbyteArray bytesOf(JNIEnv *env, KunchaiStr s) {
    const auto len = static_cast<jsize>(s.len);
    jbyteArray array = env->NewByteArray(len);
    if (array != nullptr && len > 0) {
        env->SetByteArrayRegion(array, 0, len, reinterpret_cast<const jbyte *>(s.ptr));
    }
    return array;
}

// The bytes of a Java byte[] as a string; empty for null. Kotlin refuses a path with a NUL.
std::string stringOf(JNIEnv *env, jbyteArray array) {
    if (array == nullptr) {
        return {};
    }
    const jsize len = env->GetArrayLength(array);
    std::string text(static_cast<size_t>(len), '\0');
    if (len > 0) {
        env->GetByteArrayRegion(array, 0, len, reinterpret_cast<jbyte *>(text.data()));
    }
    return text;
}

// The key codes of kunchai.h in the order Kotlin lists them (SessionKey.CODES).
constexpr uint32_t kKeyCodes[] = {
    KUNCHAI_KEY_CHAR,      KUNCHAI_KEY_SPACE,     KUNCHAI_KEY_ENTER,
    KUNCHAI_KEY_SHIFT_ENTER, KUNCHAI_KEY_BACKSPACE, KUNCHAI_KEY_ESCAPE,
    KUNCHAI_KEY_TAB,       KUNCHAI_KEY_SHIFT_TAB, KUNCHAI_KEY_UP,
    KUNCHAI_KEY_DOWN,      KUNCHAI_KEY_LEFT,      KUNCHAI_KEY_RIGHT,
    KUNCHAI_KEY_HOME,      KUNCHAI_KEY_END,       KUNCHAI_KEY_DELETE,
    KUNCHAI_KEY_PAGE_UP,   KUNCHAI_KEY_PAGE_DOWN, KUNCHAI_KEY_CHORD,
    KUNCHAI_KEY_OTHER,
};

} // namespace

#define KUNCHAI_JNI(ret, name) \
    extern "C" JNIEXPORT ret JNICALL Java_org_saacoop_kunchai_Native_##name

// Empty when the library, kunchai.h and Kotlin's copy of the key codes and page size agree;
// otherwise why not.
KUNCHAI_JNI(jbyteArray, mismatch)(JNIEnv *env, jobject, jintArray keyCodes, jint pageSize) {
    std::string why;
    if (kunchai_abi_version() != KUNCHAI_ABI_VERSION) {
        why = "the Rust library's ABI version is " + std::to_string(kunchai_abi_version()) +
              ", kunchai.h's " + std::to_string(KUNCHAI_ABI_VERSION);
    } else if (pageSize != KUNCHAI_PAGE_SIZE) {
        why = "Kotlin's page size is " + std::to_string(pageSize) + ", kunchai.h's " +
              std::to_string(KUNCHAI_PAGE_SIZE);
    } else {
        constexpr jsize count = sizeof(kKeyCodes) / sizeof(kKeyCodes[0]);
        const jsize given = keyCodes == nullptr ? 0 : env->GetArrayLength(keyCodes);
        if (given != count) {
            why = "Kotlin lists " + std::to_string(given) + " key codes, kunchai.h " +
                  std::to_string(count);
        } else {
            jint codes[count];
            env->GetIntArrayRegion(keyCodes, 0, count, codes);
            for (jsize i = 0; i < count && why.empty(); i++) {
                if (static_cast<uint32_t>(codes[i]) != kKeyCodes[i]) {
                    why = "key code " + std::to_string(i) + " is " + std::to_string(codes[i]) +
                          " in Kotlin, " + std::to_string(kKeyCodes[i]) + " in kunchai.h";
                }
            }
        }
    }
    const KunchaiStr s{reinterpret_cast<const uint8_t *>(why.data()), why.size()};
    return bytesOf(env, s);
}

// ---- Engine -----------------------------------------------------------------------------

KUNCHAI_JNI(jlong, engineNew)(JNIEnv *env, jobject, jbyteArray lexicon, jbyteArray dataDir) {
    const std::string lexiconPath = stringOf(env, lexicon);
    const std::string dataPath = stringOf(env, dataDir);
    return handleOf(kunchai_engine_new(lexiconPath.c_str(), dataPath.c_str()));
}

KUNCHAI_JNI(void, engineFree)(JNIEnv *, jobject, jlong engine) {
    kunchai_engine_free(engineOf(engine));
}

KUNCHAI_JNI(jbyteArray, engineLexiconError)(JNIEnv *env, jobject, jlong engine) {
    return bytesOf(env, kunchai_engine_lexicon_error(engineOf(engine)));
}

KUNCHAI_JNI(jbyteArray, engineLexiconInfo)(JNIEnv *env, jobject, jlong engine) {
    return bytesOf(env, kunchai_engine_lexicon_info(engineOf(engine)));
}

KUNCHAI_JNI(jbyteArray, engineMemoryError)(JNIEnv *env, jobject, jlong engine) {
    return bytesOf(env, kunchai_engine_memory_error(engineOf(engine)));
}

KUNCHAI_JNI(jboolean, engineSaveMemory)(JNIEnv *, jobject, jlong engine) {
    return kunchai_engine_save_memory(engineOf(engine)) ? JNI_TRUE : JNI_FALSE;
}

KUNCHAI_JNI(jbyteArray, engineSaveError)(JNIEnv *env, jobject, jlong engine) {
    return bytesOf(env, kunchai_engine_save_error(engineOf(engine)));
}

// ---- Session ----------------------------------------------------------------------------

KUNCHAI_JNI(jlong, sessionNew)(JNIEnv *, jobject) {
    return handleOf(kunchai_session_new());
}

KUNCHAI_JNI(void, sessionFree)(JNIEnv *, jobject, jlong session) {
    kunchai_session_free(sessionOf(session));
}

KUNCHAI_JNI(jboolean, sessionKey)(JNIEnv *, jobject, jlong session, jlong engine, jint key,
                                  jint codepoint) {
    return kunchai_session_key(sessionOf(session), engineOf(engine), static_cast<uint32_t>(key),
                               static_cast<uint32_t>(codepoint))
               ? JNI_TRUE
               : JNI_FALSE;
}

KUNCHAI_JNI(jboolean, sessionSelect)(JNIEnv *, jobject, jlong session, jlong engine, jint row) {
    if (row < 0) {
        return JNI_FALSE;
    }
    return kunchai_session_select(sessionOf(session), engineOf(engine),
                                  static_cast<size_t>(row))
               ? JNI_TRUE
               : JNI_FALSE;
}

KUNCHAI_JNI(void, sessionReset)(JNIEnv *, jobject, jlong session) {
    kunchai_session_reset(sessionOf(session));
}

KUNCHAI_JNI(void, sessionSetLearning)(JNIEnv *, jobject, jlong session, jboolean learning) {
    kunchai_session_set_learning(sessionOf(session), learning == JNI_TRUE);
}

KUNCHAI_JNI(jboolean, sessionIsDead)(JNIEnv *, jobject, jlong session) {
    return kunchai_session_is_dead(sessionOf(session)) ? JNI_TRUE : JNI_FALSE;
}

KUNCHAI_JNI(jbyteArray, sessionCommit)(JNIEnv *env, jobject, jlong session) {
    return bytesOf(env, kunchai_session_commit(sessionOf(session)));
}

KUNCHAI_JNI(jboolean, sessionIsComposing)(JNIEnv *, jobject, jlong session) {
    return kunchai_session_is_composing(sessionOf(session)) ? JNI_TRUE : JNI_FALSE;
}

KUNCHAI_JNI(jbyteArray, sessionPreedit)(JNIEnv *env, jobject, jlong session) {
    return bytesOf(env, kunchai_session_preedit(sessionOf(session)));
}

KUNCHAI_JNI(jint, sessionRowCount)(JNIEnv *, jobject, jlong session) {
    return static_cast<jint>(kunchai_session_row_count(sessionOf(session)));
}

KUNCHAI_JNI(jbyteArray, sessionRowText)(JNIEnv *env, jobject, jlong session, jint row) {
    if (row < 0) {
        return bytesOf(env, KunchaiStr{nullptr, 0});
    }
    return bytesOf(env, kunchai_session_row_text(sessionOf(session), static_cast<size_t>(row)));
}

KUNCHAI_JNI(jboolean, sessionRowIsRaw)(JNIEnv *, jobject, jlong session, jint row) {
    return row >= 0 && kunchai_session_row_is_raw(sessionOf(session), static_cast<size_t>(row))
               ? JNI_TRUE
               : JNI_FALSE;
}

KUNCHAI_JNI(jint, sessionHighlight)(JNIEnv *, jobject, jlong session) {
    return static_cast<jint>(kunchai_session_highlight(sessionOf(session)));
}

KUNCHAI_JNI(jboolean, sessionHasPrevPage)(JNIEnv *, jobject, jlong session) {
    return kunchai_session_has_prev_page(sessionOf(session)) ? JNI_TRUE : JNI_FALSE;
}

KUNCHAI_JNI(jboolean, sessionHasNextPage)(JNIEnv *, jobject, jlong session) {
    return kunchai_session_has_next_page(sessionOf(session)) ? JNI_TRUE : JNI_FALSE;
}

KUNCHAI_JNI(jboolean, sessionIsChoosing)(JNIEnv *, jobject, jlong session) {
    return kunchai_session_is_choosing(sessionOf(session)) ? JNI_TRUE : JNI_FALSE;
}
