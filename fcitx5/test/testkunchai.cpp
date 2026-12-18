// The addon in-process against fcitx's test frontend: no D-Bus, no display, no user
// configuration. The engine is the toy engine (KUNCHAI_ENGINE=toy), so nothing depends on the
// real lexicon. Every commit is checked against an expectation pushed before the key that
// makes it; a commit nobody expected, or an expectation left over, fails the run.
#include <csignal>
#include <cstdlib>
#include <filesystem>
#include <string>
#include <string_view>
#include <vector>

#include <sys/prctl.h>
#include <unistd.h>

#include <fcitx-utils/capabilityflags.h>
#include <fcitx-utils/eventdispatcher.h>
#include <fcitx-utils/key.h>
#include <fcitx-utils/log.h>
#include <fcitx-utils/macros.h>
#include <fcitx-utils/testing.h>
#include <fcitx-utils/textformatflags.h>
#include <fcitx/addonmanager.h>
#include <fcitx/candidatelist.h>
#include <fcitx/inputcontext.h>
#include <fcitx/inputcontextmanager.h>
#include <fcitx/inputmethodgroup.h>
#include <fcitx/inputmethodmanager.h>
#include <fcitx/inputpanel.h>
#include <fcitx/instance.h>

#include "testfrontend_public.h"

using namespace fcitx;

namespace {

// The flags the Wayland input-method frontend sets on its input contexts.
const CapabilityFlags kWayland{CapabilityFlag::Preedit,
                               CapabilityFlag::FormattedPreedit,
                               CapabilityFlag::SurroundingText,
                               CapabilityFlag::ClientUnfocusCommit};

class Harness {
public:
    Harness(Instance *instance, AddonInstance *frontend, ICUUID uuid)
        : frontend_(frontend), uuid_(uuid),
          ic_(instance->inputContextManager().findByUUID(uuid)) {
        FCITX_ASSERT(ic_);
    }

    InputContext *ic() { return ic_; }

    bool key(const char *name) { return key(Key(name)); }

    bool key(const Key &key) {
        return frontend_->call<ITestFrontend::sendKeyEvent>(uuid_, key, false);
    }

    void type(std::string_view text) {
        for (char c : text) {
            const std::string name(1, c);
            FCITX_ASSERT(key(name.c_str())) << "letter not consumed: " << c;
        }
    }

    void expect(const std::string &commit) {
        frontend_->call<ITestFrontend::pushCommitExpectation>(commit);
    }

    std::string preedit() {
        auto &panel = ic_->inputPanel();
        return ic_->capabilityFlags().test(CapabilityFlag::Preedit)
                   ? panel.clientPreedit().toString()
                   : panel.preedit().toString();
    }

    std::vector<std::string> rows() {
        std::vector<std::string> texts;
        if (auto list = ic_->inputPanel().candidateList()) {
            for (int i = 0; i < list->size(); i++) {
                texts.push_back(list->candidate(i).text().toString());
            }
        }
        return texts;
    }

    int cursor() {
        auto list = ic_->inputPanel().candidateList();
        FCITX_ASSERT(list);
        return list->cursorIndex();
    }

    void assertIdle() {
        FCITX_ASSERT(ic_->inputPanel().empty()) << "panel not cleared";
        FCITX_ASSERT(ic_->inputPanel().clientPreedit().empty());
    }

private:
    AddonInstance *frontend_;
    ICUUID uuid_;
    InputContext *ic_;
};

using Rows = std::vector<std::string>;

void testKeys(Harness &h) {
    auto *ic = h.ic();
    ic->setCapabilityFlags(kWayland);

    // kon + Space commits คน and no space.
    h.expect("คน");
    h.type("kon");
    FCITX_ASSERT(h.preedit() == "kon") << h.preedit();
    FCITX_ASSERT((h.rows() == Rows{"คน", "ก้น", "ค้น", "kon"}));
    FCITX_ASSERT(h.cursor() == 0);
    FCITX_ASSERT(h.key("space"));
    h.assertIdle();

    // The client preedit is underlined and never committed by fcitx.
    h.type("kon");
    const Text &preedit = ic->inputPanel().clientPreedit();
    FCITX_ASSERT(preedit.size() == 1);
    FCITX_ASSERT(preedit.formatAt(0).test(TextFormatFlag::DontCommit));
    FCITX_ASSERT(preedit.formatAt(0).test(TextFormatFlag::Underline));
    FCITX_ASSERT(preedit.toStringForCommit().empty());
    FCITX_ASSERT(preedit.cursor() == 3);

    // Escape commits nothing: the next expectation is for a later key.
    FCITX_ASSERT(h.key("Escape"));
    h.assertIdle();

    // While typing, a digit 0 to 4 right after a letter is the tone of the
    // syllable that ends there: it joins the buffer and picks no row.
    // Backspace takes it off again.
    h.type("kon");
    FCITX_ASSERT(h.key("2"));
    FCITX_ASSERT(h.preedit() == "kon2") << h.preedit();
    FCITX_ASSERT((h.rows() == Rows{"คน", "ก้น", "ค้น", "kon2"}));
    FCITX_ASSERT(h.key("BackSpace"));
    FCITX_ASSERT(h.preedit() == "kon") << h.preedit();
    FCITX_ASSERT(h.key("0"));
    FCITX_ASSERT(h.preedit() == "kon0") << h.preedit();
    // A second digit is no tone: like any other character it commits the
    // first row and itself. So does a digit from 5 to 9.
    h.expect("คน2");
    FCITX_ASSERT(h.key("2"));
    h.assertIdle();
    h.type("kon");
    h.expect("คน6");
    FCITX_ASSERT(h.key("6"));
    h.assertIdle();

    // Once the highlight has been moved, a digit commits that row of the
    // page; a digit with no row is swallowed.
    h.type("kon");
    FCITX_ASSERT(h.key("Down"));
    FCITX_ASSERT(h.key("Up"));
    FCITX_ASSERT(h.cursor() == 0);
    FCITX_ASSERT(h.key("6"));
    FCITX_ASSERT(h.preedit() == "kon");
    h.expect("ก้น");
    FCITX_ASSERT(h.key("2"));
    h.assertIdle();

    // Typing again after the highlight was moved goes back to tones.
    h.type("kon");
    FCITX_ASSERT(h.key("Down"));
    h.type("g");
    FCITX_ASSERT(h.cursor() == 0);
    FCITX_ASSERT(h.key("BackSpace"));
    FCITX_ASSERT(h.key("1"));
    FCITX_ASSERT(h.preedit() == "kon1") << h.preedit();
    FCITX_ASSERT(h.key("Escape"));
    h.assertIdle();

    // Enter commits the highlighted row.
    h.type("kon");
    FCITX_ASSERT(h.key("Down"));
    FCITX_ASSERT(h.cursor() == 1);
    FCITX_ASSERT(h.key("Tab"));
    FCITX_ASSERT(h.cursor() == 2);
    FCITX_ASSERT(h.key("Shift+Tab"));
    FCITX_ASSERT(h.cursor() == 1);
    h.expect("ก้น");
    FCITX_ASSERT(h.key("Return"));
    h.assertIdle();

    // Shift+Enter commits the Latin as typed.
    h.type("Kon");
    h.expect("Kon");
    FCITX_ASSERT(h.key("Shift+Return"));
    h.assertIdle();

    // The same for keypad Enter, whose Shift normalizing drops (key-1).
    h.type("Kon");
    h.expect("Kon");
    FCITX_ASSERT(h.key("Shift+KP_Enter"));
    h.assertIdle();

    // Shift+keypad Tab moves the highlight up, like Shift+Tab (key-1).
    h.type("kon");
    FCITX_ASSERT(h.key("KP_Tab"));
    FCITX_ASSERT(h.key("KP_Tab"));
    FCITX_ASSERT(h.cursor() == 2);
    FCITX_ASSERT(h.key("Shift+KP_Tab"));
    FCITX_ASSERT(h.cursor() == 1) << h.cursor();
    FCITX_ASSERT(h.key("Escape"));
    h.assertIdle();

    // Punctuation commits the highlighted row and itself as one string, and is
    // consumed: a commit followed by a forwarded key can be reordered by fast
    // Wayland clients. With the highlight moved, digits past the page's rows
    // are typed the same way.
    h.type("kon");
    h.expect("คน,");
    FCITX_ASSERT(h.key("comma"));
    h.assertIdle();
    h.type("kon");
    FCITX_ASSERT(h.key("Down"));
    h.expect("ก้น7");
    FCITX_ASSERT(h.key("7"));
    h.assertIdle();
    h.type("kon");
    h.expect("คน.");
    FCITX_ASSERT(h.key("KP_Decimal"));
    h.assertIdle();

    // A partial commit keeps composing the rest.
    h.type("kraikin");
    FCITX_ASSERT((h.rows() == Rows{"ใครกิน", "ใคร", "ไกล", "kraikin"}));
    h.expect("ใคร");
    FCITX_ASSERT(h.key("Down"));
    FCITX_ASSERT(h.key("2"));
    FCITX_ASSERT(h.preedit() == "kin") << h.preedit();
    FCITX_ASSERT((h.rows() == Rows{"กิน", "kin"}));
    h.expect("กิน");
    FCITX_ASSERT(h.key("space"));
    h.assertIdle();

    // A row that takes part of the buffer takes its tone digit with it.
    h.type("krai1kin");
    FCITX_ASSERT(h.key("Down"));
    FCITX_ASSERT(h.cursor() == 1);
    h.expect("ใคร");
    FCITX_ASSERT(h.key("Return"));
    FCITX_ASSERT(h.preedit() == "kin") << h.preedit();
    FCITX_ASSERT(h.key("Escape"));
    h.assertIdle();

    // Backspace, and the swallowed cursor keys.
    h.type("konn");
    FCITX_ASSERT(h.key("BackSpace"));
    FCITX_ASSERT(h.preedit() == "kon");
    for (const char *name : {"Left", "Right", "Home", "End", "Delete"}) {
        FCITX_ASSERT(h.key(name)) << name;
    }
    FCITX_ASSERT(h.preedit() == "kon");

    // A chord while composing is not consumed and keeps the buffer, whatever
    // the modifier other than Shift and Caps Lock (key-2: Hyper is Mod3).
    for (const char *name : {"Control+a", "Alt+a", "Super+a", "Hyper+a"}) {
        FCITX_ASSERT(!h.key(name)) << name;
        FCITX_ASSERT(h.preedit() == "kon") << name << ": " << h.preedit();
    }
    // Caps Lock and Num Lock are not chords.
    FCITX_ASSERT(h.key(Key(FcitxKey_K, KeyStates{KeyState::CapsLock,
                                                  KeyState::NumLock})));
    FCITX_ASSERT(h.preedit() == "konK") << h.preedit();
    FCITX_ASSERT(h.key("BackSpace"));
    // AltGr (Mod5) only picks another character on the same key: it types,
    // as the key would without it (key-3).
    h.expect("คน@");
    FCITX_ASSERT(h.key(Key(FcitxKey_at, KeyStates{KeyState::Mod5})));
    h.assertIdle();
    h.type("kon");

    // A mouse click on a row commits it.
    auto list = ic->inputPanel().candidateList();
    FCITX_ASSERT(list && list->size() == 4);
    FCITX_ASSERT(list->label(0).toString() == "1. ") << list->label(0).toString();
    FCITX_ASSERT(!list->toPageable()->hasPrev());
    FCITX_ASSERT(!list->toPageable()->hasNext());
    h.expect("ค้น");
    list->candidate(2).select(ic);
    h.assertIdle();
    list.reset();

    // Not composing: a Ctrl+letter, digits, Space and Enter reach the application.
    FCITX_ASSERT(!h.key("Control+k"));
    FCITX_ASSERT(!h.key("Hyper+k"));
    FCITX_ASSERT(!h.key("1"));
    FCITX_ASSERT(!h.key("space"));
    FCITX_ASSERT(!h.key("Return"));
    FCITX_ASSERT(!h.key("BackSpace"));
    FCITX_ASSERT(!h.key("apostrophe"));
    h.assertIdle();
}

void testFocusAndReset(Instance *instance, Harness &h) {
    auto *ic = h.ic();

    // Focus-out on Wayland commits nothing and clears.
    ic->setCapabilityFlags(kWayland);
    h.type("kon");
    ic->focusOut();
    h.assertIdle();
    ic->focusIn();
    h.type("dee");
    FCITX_ASSERT(h.preedit() == "dee") << "the old buffer is gone";
    h.expect("ดี");
    FCITX_ASSERT(h.key("space"));

    // Without ClientUnfocusCommit fcitx itself commits the client preedit on
    // focus-out; DontCommit keeps it from doing so.
    ic->setCapabilityFlags(CapabilityFlag::Preedit);
    h.type("kon");
    ic->focusOut();
    h.assertIdle();
    ic->focusIn();

    // Without client preedit the preedit is shown in the popup, and focus-out
    // still commits nothing.
    ic->setCapabilityFlags(CapabilityFlags{});
    h.type("kon");
    FCITX_ASSERT(ic->inputPanel().preedit().toString() == "kon");
    FCITX_ASSERT(ic->inputPanel().clientPreedit().empty());
    ic->focusOut();
    h.assertIdle();
    ic->focusIn();

    // A client reset discards the composition.
    ic->setCapabilityFlags(kWayland);
    h.type("kon");
    ic->reset();
    h.assertIdle();

    // Switching input method commits nothing.
    h.type("narak");
    instance->setCurrentInputMethod(ic, "keyboard-us", false);
    FCITX_ASSERT(instance->inputMethod(ic) == "keyboard-us");
    h.assertIdle();
    instance->setCurrentInputMethod(ic, "kunchai", false);
    h.expect("คน");
    h.type("kon");
    FCITX_ASSERT(h.key("space"));

    // Password fields are left alone.
    ic->setCapabilityFlags(CapabilityFlags{CapabilityFlag::Password} | kWayland);
    FCITX_ASSERT(!h.key("k"));
    h.assertIdle();
    ic->setCapabilityFlags(kWayland);
}

void testCompose(Harness &h) {
    // A sequence from the test's XCompose file, typed while not composing.
    h.expect("ไทย");
    FCITX_ASSERT(h.key("Multi_key"));
    FCITX_ASSERT(h.key("t"));
    h.assertIdle();
    FCITX_ASSERT(h.key("h"));
    h.assertIdle();
    // Letters start a buffer again afterwards.
    h.type("kon");
    h.expect("คน");
    FCITX_ASSERT(h.key("space"));
}

void scheduleTest(Instance *instance) {
    instance->eventDispatcher().schedule([instance]() {
        FCITX_ASSERT(instance->addonManager().addon("kunchai", true));

        auto group = instance->inputMethodManager().currentGroup();
        group.inputMethodList().clear();
        group.inputMethodList().push_back(InputMethodGroupItem("keyboard-us"));
        group.inputMethodList().push_back(InputMethodGroupItem("kunchai"));
        group.setDefaultInputMethod("");
        instance->inputMethodManager().setGroup(group);

        auto *frontend = instance->addonManager().addon("testfrontend");
        FCITX_ASSERT(frontend);
        auto uuid =
            frontend->call<ITestFrontend::createInputContext>("testkunchai");
        Harness h(instance, frontend, uuid);
        h.ic()->focusIn();
        instance->setCurrentInputMethod(h.ic(), "kunchai", false);
        FCITX_ASSERT(instance->inputMethod(h.ic()) == "kunchai");

        testKeys(h);
        testFocusAndReset(instance, h);
        testCompose(h);

        frontend->call<ITestFrontend::destroyInputContext>(uuid);
    });
    instance->eventDispatcher().schedule([instance]() { instance->exit(); });
}

// A failed FCITX_ASSERT aborts. Exit with a status instead of dumping core, so a failing test
// does not raise a desktop crash report.
void exitOnAbort(int) {
    static const char message[] = "testkunchai: assertion failed\n";
    (void)!write(STDERR_FILENO, message, sizeof(message) - 1);
    _exit(134);
}

} // namespace

int main() {
    prctl(PR_SET_DUMPABLE, 0);
    std::signal(SIGABRT, exitOnAbort);

    // The test's own data home and compose file, under the build tree.
    const std::string home = TESTING_BINARY_DIR "/test/home";
    std::filesystem::remove_all(home);
    std::filesystem::create_directories(home);
    setenv("XDG_DATA_HOME", home.c_str(), 1);
    setenv("XCOMPOSEFILE", TESTING_BINARY_DIR "/test/XCompose", 1);
    setenv("KUNCHAI_ENGINE", "toy", 1);
    unsetenv("KUNCHAI_LEXICON");

    // Addon libraries from <build>/bin, .conf files from <build>/test, plus fcitx's own
    // testing addons. User and system fcitx dirs are skipped.
    setupTestingEnvironmentPath(TESTING_BINARY_DIR, {"bin"},
                                {TESTING_BINARY_DIR "/test"});
    char arg0[] = "testkunchai";
    char arg1[] = "--disable=all";
    char arg2[] = "--enable=testim,testfrontend,kunchai";
    char *argv[] = {arg0, arg1, arg2};
    Log::setLogRule("default=3,kunchai=5");
    Instance instance(FCITX_ARRAY_SIZE(argv), argv);
    instance.addonManager().registerDefaultLoader(nullptr);
    scheduleTest(&instance);
    instance.exec();
    return 0;
}
