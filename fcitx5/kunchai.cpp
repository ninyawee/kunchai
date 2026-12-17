// The kunchai input method for fcitx5. It maps fcitx keys to session keys and renders the
// session's view; every input decision is made by the Rust session behind kunchai.h.
#include <cstddef>
#include <cstdint>
#include <memory>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>

#include <fcitx-utils/capabilityflags.h>
#include <fcitx-utils/key.h>
#include <fcitx-utils/keysym.h>
#include <fcitx-utils/log.h>
#include <fcitx-utils/textformatflags.h>
#include <fcitx-utils/trackableobject.h>
#include <fcitx/addonfactory.h>
#include <fcitx/addoninstance.h>
#include <fcitx/addonmanager.h>
#include <fcitx/candidatelist.h>
#include <fcitx/event.h>
#include <fcitx/inputcontext.h>
#include <fcitx/inputcontextmanager.h>
#include <fcitx/inputcontextproperty.h>
#include <fcitx/inputmethodengine.h>
#include <fcitx/inputmethodentry.h>
#include <fcitx/inputpanel.h>
#include <fcitx/instance.h>
#include <fcitx/text.h>
#include <fcitx/userinterface.h>

#include "kunchai.h"

namespace kunchai {

FCITX_DEFINE_LOG_CATEGORY(kunchai_log, "kunchai");
#define KUNCHAI_WARN() FCITX_LOGC(::kunchai::kunchai_log, Warn)
#define KUNCHAI_INFO() FCITX_LOGC(::kunchai::kunchai_log, Info)

namespace {

std::string toString(KunchaiStr s) {
    return s.len ? std::string(reinterpret_cast<const char *>(s.ptr), s.len)
                 : std::string();
}

const fcitx::KeyList &selectionKeys() {
    static const fcitx::KeyList keys{
        fcitx::Key(FcitxKey_1), fcitx::Key(FcitxKey_2), fcitx::Key(FcitxKey_3),
        fcitx::Key(FcitxKey_4), fcitx::Key(FcitxKey_5), fcitx::Key(FcitxKey_6),
    };
    static_assert(KUNCHAI_PAGE_SIZE == 6, "one selection key per row of a page");
    return keys;
}

// Held modifiers that make a key a shortcut rather than typing: anything but
// Shift, the locks (Caps Lock, Num Lock) and AltGr (Mod5), which only picks
// another character on the same key, as Shift does.
constexpr fcitx::KeyStates kChordStates{
    fcitx::KeyState::Ctrl,   fcitx::KeyState::Alt,    fcitx::KeyState::Hyper,
    fcitx::KeyState::Super,  fcitx::KeyState::Super2, fcitx::KeyState::Hyper2,
    fcitx::KeyState::Meta};

// The session key code for an fcitx key that is not a chord. `key` is the
// normalized key; `shift` is read from the raw key, because normalizing drops
// Shift from keys that have a character, such as keypad Enter. For
// KUNCHAI_KEY_CHAR, `codepoint` receives the character.
uint32_t sessionKey(const fcitx::Key &key, bool shift, uint32_t &codepoint) {
    switch (key.sym()) {
    case FcitxKey_space:
    case FcitxKey_KP_Space:
        return KUNCHAI_KEY_SPACE;
    case FcitxKey_Return:
    case FcitxKey_KP_Enter:
    case FcitxKey_ISO_Enter:
        return shift ? KUNCHAI_KEY_SHIFT_ENTER : KUNCHAI_KEY_ENTER;
    case FcitxKey_BackSpace:
        return KUNCHAI_KEY_BACKSPACE;
    case FcitxKey_Escape:
        return KUNCHAI_KEY_ESCAPE;
    case FcitxKey_Tab:
    case FcitxKey_KP_Tab:
        return shift ? KUNCHAI_KEY_SHIFT_TAB : KUNCHAI_KEY_TAB;
    case FcitxKey_ISO_Left_Tab:
        return KUNCHAI_KEY_SHIFT_TAB;
    case FcitxKey_Up:
    case FcitxKey_KP_Up:
        return KUNCHAI_KEY_UP;
    case FcitxKey_Down:
    case FcitxKey_KP_Down:
        return KUNCHAI_KEY_DOWN;
    case FcitxKey_Left:
    case FcitxKey_KP_Left:
        return KUNCHAI_KEY_LEFT;
    case FcitxKey_Right:
    case FcitxKey_KP_Right:
        return KUNCHAI_KEY_RIGHT;
    case FcitxKey_Home:
    case FcitxKey_KP_Home:
        return KUNCHAI_KEY_HOME;
    case FcitxKey_End:
    case FcitxKey_KP_End:
        return KUNCHAI_KEY_END;
    case FcitxKey_Delete:
    case FcitxKey_KP_Delete:
        return KUNCHAI_KEY_DELETE;
    case FcitxKey_Page_Up:
    case FcitxKey_KP_Page_Up:
        return KUNCHAI_KEY_PAGE_UP;
    case FcitxKey_Page_Down:
    case FcitxKey_KP_Page_Down:
        return KUNCHAI_KEY_PAGE_DOWN;
    default:
        break;
    }
    const uint32_t c = fcitx::Key::keySymToUnicode(key.sym());
    const bool printable = c >= 0x20 && c != 0x7f && !(c >= 0x80 && c < 0xa0);
    if (printable) {
        codepoint = c;
        return KUNCHAI_KEY_CHAR;
    }
    return KUNCHAI_KEY_OTHER;
}

struct EngineDeleter {
    void operator()(KunchaiEngine *e) const { kunchai_engine_free(e); }
};
struct SessionDeleter {
    void operator()(KunchaiSession *s) const { kunchai_session_free(s); }
};

} // namespace

class Kunchai;

// One text field's session, kept as a property of its input context.
class KunchaiState final : public fcitx::InputContextProperty {
public:
    KunchaiState(Kunchai *engine, fcitx::InputContext *ic)
        : engine_(engine), ic_(ic), session_(kunchai_session_new()) {}

    void keyEvent(fcitx::KeyEvent &event);
    // Commits row `row` of the current page (a mouse click).
    void selectRow(size_t row);
    // Sends a key that only moves within the candidates (paging, highlight).
    void moveKey(uint32_t key);
    // Drops the composition and the left context; commits nothing.
    void reset();

private:
    bool composing() const {
        return kunchai_session_is_composing(session_.get());
    }
    // Runs fcitx's compose handling as the keyboard engine does. Returns true
    // when compose took the key.
    bool handleCompose(fcitx::KeyEvent &event);
    // Commits what the last session call produced.
    void commitPending();
    void render();
    void noteIfDead();

    Kunchai *engine_;
    fcitx::InputContext *ic_;
    std::unique_ptr<KunchaiSession, SessionDeleter> session_;
    bool reportedDead_ = false;
};

// The candidate list of one page. The session owns paging and the highlight,
// so paging and cursor moves asked for by the UI go to the session, which then
// renders a new list.
class PageList final : public fcitx::CommonCandidateList {
public:
    PageList(Kunchai *engine, fcitx::InputContext *ic, bool hasPrev,
             bool hasNext)
        : engine_(engine), ic_(ic->watch()), hasPrev_(hasPrev),
          hasNext_(hasNext) {}

    bool hasPrev() const override { return hasPrev_; }
    bool hasNext() const override { return hasNext_; }
    void prev() override { send(KUNCHAI_KEY_PAGE_UP); }
    void next() override { send(KUNCHAI_KEY_PAGE_DOWN); }
    bool usedNextBefore() const override { return hasPrev_; }
    void prevCandidate() override { send(KUNCHAI_KEY_UP); }
    void nextCandidate() override { send(KUNCHAI_KEY_DOWN); }

private:
    void send(uint32_t key);

    Kunchai *engine_;
    fcitx::TrackableObjectReference<fcitx::InputContext> ic_;
    bool hasPrev_;
    bool hasNext_;
};

class RowWord final : public fcitx::CandidateWord {
public:
    RowWord(Kunchai *engine, std::string text, size_t row)
        : fcitx::CandidateWord(fcitx::Text(std::move(text))), engine_(engine),
          row_(row) {}
    void select(fcitx::InputContext *ic) const override;

private:
    Kunchai *engine_;
    size_t row_;
};

class Kunchai final : public fcitx::InputMethodEngineV2 {
public:
    explicit Kunchai(fcitx::Instance *instance)
        : instance_(instance), core_(kunchai_engine_new(nullptr, nullptr)),
          factory_([this](fcitx::InputContext &ic) {
              return new KunchaiState(this, &ic);
          }) {
        if (kunchai_abi_version() != KUNCHAI_ABI_VERSION) {
            throw std::runtime_error("kunchai: library and header disagree");
        }
        if (!core_) {
            throw std::runtime_error("kunchai: the engine could not be made");
        }
        if (auto why = toString(kunchai_engine_lexicon_error(core_.get()));
            !why.empty()) {
            KUNCHAI_WARN() << "lexicon not loaded, offering only the typed "
                              "Latin: "
                           << why;
        } else {
            KUNCHAI_INFO() << "lexicon "
                           << toString(kunchai_engine_lexicon_info(core_.get()));
        }
        if (auto why = toString(kunchai_engine_memory_error(core_.get()));
            !why.empty()) {
            KUNCHAI_WARN() << "memory: " << why;
        }
        instance_->inputContextManager().registerProperty("kunchaiState",
                                                          &factory_);
    }

    void keyEvent(const fcitx::InputMethodEntry & /*entry*/,
                  fcitx::KeyEvent &event) override {
        state(event.inputContext())->keyEvent(event);
    }

    // Called on focus-out, on switching input method and on deactivation. It
    // never commits: on Wayland the text would land in the next window.
    void deactivate(const fcitx::InputMethodEntry & /*entry*/,
                    fcitx::InputContextEvent &event) override {
        state(event.inputContext())->reset();
        saveMemory();
    }

    void reset(const fcitx::InputMethodEntry & /*entry*/,
               fcitx::InputContextEvent &event) override {
        state(event.inputContext())->reset();
    }

    fcitx::Instance *instance() { return instance_; }
    KunchaiEngine *core() { return core_.get(); }
    KunchaiState *state(fcitx::InputContext *ic) {
        return ic->propertyFor(&factory_);
    }

private:
    // Cheap when nothing was learned since the last save. A failure is logged
    // the first time it happens, not at every focus change.
    void saveMemory() {
        if (!kunchai_engine_save_memory(core_.get())) {
            if (auto why = toString(kunchai_engine_save_error(core_.get()));
                !why.empty()) {
                KUNCHAI_WARN() << "memory save: " << why;
            }
        }
    }

    fcitx::Instance *instance_;
    // Declared before factory_, so every session is freed before the engine.
    std::unique_ptr<KunchaiEngine, EngineDeleter> core_;
    fcitx::FactoryFor<KunchaiState> factory_;
};

void PageList::send(uint32_t key) {
    if (auto *ic = ic_.get()) {
        engine_->state(ic)->moveKey(key);
    }
}

void RowWord::select(fcitx::InputContext *ic) const {
    engine_->state(ic)->selectRow(row_);
}

bool KunchaiState::handleCompose(fcitx::KeyEvent &event) {
    const std::optional<std::string> composed =
        engine_->instance()->processComposeString(ic_, event.key().sym());
    if (!composed) {
        // Inside a compose sequence, or one that was just cancelled.
        event.filterAndAccept();
        return true;
    }
    if (composed->empty()) {
        return false;
    }
    kunchai_session_reset(session_.get());
    ic_->commitString(*composed);
    event.filterAndAccept();
    return true;
}

void KunchaiState::keyEvent(fcitx::KeyEvent &event) {
    if (event.isRelease()) {
        return;
    }
    if (ic_->capabilityFlags().test(fcitx::CapabilityFlag::Password)) {
        return;
    }
    const fcitx::Key &key = event.key();
    if (key.isModifier()) {
        return;
    }
    // Modifiers come from the raw key: normalizing drops some (Shift on keypad
    // Enter, Meta, Hyper2) and keeps others (Hyper) on an upper-cased letter.
    const fcitx::KeyStates held = event.rawKey().states();
    const bool chord = held.testAny(kChordStates);
    const bool wasComposing = composing();
    if (!wasComposing && !chord && handleCompose(event)) {
        return;
    }

    uint32_t codepoint = 0;
    const uint32_t code =
        chord ? KUNCHAI_KEY_CHORD
              : sessionKey(key, held.test(fcitx::KeyState::Shift), codepoint);
    const bool consumed =
        kunchai_session_key(session_.get(), engine_->core(), code, codepoint);
    noteIfDead();
    commitPending();
    if (consumed) {
        event.filterAndAccept();
    }
    if (wasComposing || composing()) {
        render();
    }
}

void KunchaiState::selectRow(size_t row) {
    kunchai_session_select(session_.get(), engine_->core(), row);
    noteIfDead();
    commitPending();
    render();
}

void KunchaiState::moveKey(uint32_t key) {
    kunchai_session_key(session_.get(), engine_->core(), key, 0);
    noteIfDead();
    render();
}

void KunchaiState::reset() {
    kunchai_session_reset(session_.get());
    render();
}

void KunchaiState::commitPending() {
    std::string text = toString(kunchai_session_commit(session_.get()));
    if (!text.empty()) {
        ic_->commitString(text);
    }
}

void KunchaiState::noteIfDead() {
    if (!reportedDead_ && kunchai_session_is_dead(session_.get())) {
        reportedDead_ = true;
        KUNCHAI_WARN() << "this text field's session failed and is disabled";
    }
}

void KunchaiState::render() {
    auto &panel = ic_->inputPanel();
    panel.reset();
    KunchaiSession *s = session_.get();
    if (composing()) {
        const std::string latin = toString(kunchai_session_preedit(s));
        fcitx::Text preedit;
        if (ic_->capabilityFlags().test(fcitx::CapabilityFlag::Preedit)) {
            // DontCommit: neither fcitx nor a Qt client commits this on focus loss.
            preedit.append(latin,
                           fcitx::TextFormatFlags{
                               fcitx::TextFormatFlag::Underline,
                               fcitx::TextFormatFlag::DontCommit});
            preedit.setCursor(static_cast<int>(latin.size()));
            panel.setClientPreedit(preedit);
        } else {
            preedit.append(latin);
            preedit.setCursor(static_cast<int>(latin.size()));
            panel.setPreedit(preedit);
        }

        auto list = std::make_unique<PageList>(
            engine_, ic_, kunchai_session_has_prev_page(s),
            kunchai_session_has_next_page(s));
        list->setPageSize(KUNCHAI_PAGE_SIZE);
        list->setSelectionKey(selectionKeys());
        const size_t rows = kunchai_session_row_count(s);
        for (size_t row = 0; row < rows; row++) {
            list->append<RowWord>(engine_,
                                  toString(kunchai_session_row_text(s, row)),
                                  row);
        }
        if (rows > 0) {
            list->setGlobalCursorIndex(
                static_cast<int>(kunchai_session_highlight(s)));
        }
        panel.setCandidateList(std::move(list));
    }
    ic_->updatePreedit();
    ic_->updateUserInterface(fcitx::UserInterfaceComponent::InputPanel);
}

class KunchaiFactory final : public fcitx::AddonFactory {
public:
    fcitx::AddonInstance *create(fcitx::AddonManager *manager) override {
        return new Kunchai(manager->instance());
    }
};

} // namespace kunchai

// Exports fcitx_addon_factory_instance_kunchai: the suffix is the addon's
// unique name, the basename of addon/kunchai.conf.
FCITX_ADDON_FACTORY_V2(kunchai, kunchai::KunchaiFactory)
