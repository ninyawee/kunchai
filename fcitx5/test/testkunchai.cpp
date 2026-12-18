// The addon in-process against fcitx's test frontend: no D-Bus, no display, no user
// configuration. The engine is the toy engine (KUNCHAI_ENGINE=toy), so nothing depends on the
// real lexicon. Every commit is checked against an expectation pushed before the key that
// makes it; a commit nobody expected, or an expectation left over, fails the run.
#include <csignal>
#include <cstdlib>
#include <filesystem>
#include <initializer_list>
#include <string>
#include <string_view>
#include <utility>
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

    void release(const Key &key) {
        frontend_->call<ITestFrontend::sendKeyEvent>(uuid_, key, true);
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

    // The label fcitx shows beside each row of the page.
    std::vector<std::string> labels() {
        std::vector<std::string> texts;
        if (auto list = ic_->inputPanel().candidateList()) {
            for (int i = 0; i < list->size(); i++) {
                texts.push_back(list->label(i).toString());
            }
        }
        return texts;
    }

    // True when there are rows and none has a label.
    bool unnumbered() {
        const auto shown = labels();
        if (shown.empty()) {
            return false;
        }
        for (const auto &label : shown) {
            if (!label.empty()) {
                return false;
            }
        }
        return true;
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
    // While typing the rows have no numbers (see testLabels).
    FCITX_ASSERT(list->label(0).toString().empty()) << list->label(0).toString();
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

// The rows are numbered only while a digit picks one: from the first key that
// moves the highlight until the buffer changes. While typing, when a digit is a
// tone, they have no labels.
void testLabels(Harness &h) {
    auto *ic = h.ic();
    ic->setCapabilityFlags(kWayland);
    const Rows none{"", "", "", ""};
    const Rows numbered{"1. ", "2. ", "3. ", "4. "};

    h.type("kon");
    FCITX_ASSERT(h.labels() == none) << h.labels();
    FCITX_ASSERT((h.rows() == Rows{"คน", "ก้น", "ค้น", "kon"}));
    FCITX_ASSERT(h.key("2"));
    FCITX_ASSERT(h.preedit() == "kon2") << h.preedit();
    FCITX_ASSERT(h.labels() == none) << h.labels();
    FCITX_ASSERT(h.key("BackSpace"));

    // Each key that moves the highlight numbers the rows; a letter, an
    // apostrophe and Backspace take the numbers away again.
    for (const char *mover : {"Down", "Up", "Tab", "Shift+Tab", "Page_Down",
                              "Page_Up", "KP_Down", "KP_Page_Down"}) {
        FCITX_ASSERT(h.key(mover)) << mover;
        FCITX_ASSERT(h.labels() == numbered) << mover << ": " << h.labels();
        // Keys that neither move the highlight nor edit the buffer keep them.
        FCITX_ASSERT(h.key("Left"));
        FCITX_ASSERT(h.labels() == numbered) << mover << ", then Left";
        FCITX_ASSERT(h.key("BackSpace"));
        FCITX_ASSERT(h.preedit() == "ko") << h.preedit();
        FCITX_ASSERT(h.unnumbered())
            << mover << ", then BackSpace: " << h.labels();
        h.type("n");
    }
    for (const char *edit : {"g", "apostrophe"}) {
        FCITX_ASSERT(h.key("Down"));
        FCITX_ASSERT(h.key(edit)) << edit;
        FCITX_ASSERT(h.unnumbered()) << edit << ": " << h.labels();
        FCITX_ASSERT(h.key("BackSpace"));
    }
    FCITX_ASSERT(h.preedit() == "kon") << h.preedit();

    // Rows without labels are still clicked as before.
    auto list = ic->inputPanel().candidateList();
    FCITX_ASSERT(list && list->size() == 4);
    h.expect("ก้น");
    list->candidate(1).select(ic);
    h.assertIdle();
    list.reset();

    // A pick that leaves letters composing goes back to typing: by digit and
    // by a click on a numbered row.
    h.type("kraikin");
    FCITX_ASSERT(h.key("Down"));
    FCITX_ASSERT((h.labels() == Rows{"1. ", "2. ", "3. ", "4. "}));
    h.expect("ใคร");
    FCITX_ASSERT(h.key("2"));
    FCITX_ASSERT(h.preedit() == "kin") << h.preedit();
    FCITX_ASSERT(h.unnumbered()) << h.labels();
    FCITX_ASSERT(h.key("Escape"));
    h.assertIdle();
    h.type("kraikin");
    FCITX_ASSERT(h.key("Down"));
    list = ic->inputPanel().candidateList();
    h.expect("ใคร");
    list->candidate(1).select(ic);
    list.reset();
    FCITX_ASSERT(h.preedit() == "kin") << h.preedit();
    FCITX_ASSERT(h.unnumbered()) << h.labels();
    FCITX_ASSERT(h.key("Escape"));
    h.assertIdle();

    // Focus loss and a client reset drop the numbers with the buffer.
    h.type("kon");
    FCITX_ASSERT(h.key("Down"));
    ic->focusOut();
    h.assertIdle();
    ic->focusIn();
    h.type("kon");
    FCITX_ASSERT(h.labels() == none) << h.labels();
    FCITX_ASSERT(h.key("Down"));
    ic->reset();
    h.assertIdle();
    h.type("kon");
    FCITX_ASSERT(h.labels() == none) << h.labels();
    FCITX_ASSERT(h.key("Escape"));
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

// XKB keycodes (evdev + 8) of a pc105 keyboard, and what the Thai Kedmanee layout gives at
// them: what a client sends while the system's XKB group is Thai.
constexpr int kCode1 = 10, kCode2 = 11, kCode3 = 12, kCodeT = 28, kCodeO = 32,
              kCodeLeftBracket = 34, kCodeH = 43, kCodeK = 45, kCodeN = 57,
              kCodeC = 54, kCodeS = 39, kCodeL = 46, kCodeV = 55, kCodeA = 38,
              kCodeX = 53, kCodePeriod = 60, kCodeSlash = 61, kCodeQ = 24,
              kCodeMinus = 20, kCodeDown = 116;

Key thai(uint32_t unicode, int code, KeyStates states = KeyStates()) {
    return Key(Key::keySymFromUnicode(unicode), states, code);
}
Key latin(KeySym sym, int code, KeyStates states = KeyStates()) {
    return Key(sym, states, code);
}
// Kedmanee at the k, o, n, 2, period, t and h positions.
const Key thK = thai(0x0e32, kCodeK);   // า
const Key thO = thai(0x0e19, kCodeO);   // น
const Key thN = thai(0x0e37, kCodeN);   // ื
const Key th2 = latin(FcitxKey_slash, kCode2);
const Key thPeriod = thai(0x0e43, kCodePeriod); // ใ
const Key thT = thai(0x0e30, kCodeT);   // ะ
const Key thH = thai(0x0e49, kCodeH);   // ้
// A Latin letter at its key: what a US keyboard sends, and it says the layout is Latin.
const Key usQ = latin(FcitxKey_q, kCodeQ);

// A key by its US legend: its keycode, and what Kedmanee gives there. The digit row gives
// Thai characters on the Thai group, and a slash on the 2 key.
struct Legend {
    char us;
    int code;
    uint32_t kedmanee;
};
constexpr Legend kLegends[] = {
    {'m', 58, 0x0e17},     {'a', kCodeA, 0x0e1f}, {'i', 31, 0x0e23},
    {'d', 40, 0x0e01},     {'k', kCodeK, 0x0e32}, {'o', kCodeO, 0x0e19},
    {'n', kCodeN, 0x0e37}, {'2', kCode2, '/'},    {'4', 13, 0x0e20},
    {'5', 14, 0x0e16},
};
// The key with that legend as the US group gives it, or as the Thai group does. 'D' is Down.
Key legendKey(char legend, bool thaiGroup) {
    if (legend == 'D') {
        return latin(FcitxKey_Down, kCodeDown);
    }
    for (const Legend &l : kLegends) {
        if (l.us == legend) {
            return thai(thaiGroup ? l.kedmanee : static_cast<uint32_t>(l.us), l.code);
        }
    }
    FCITX_ASSERT(false) << "no such legend: " << legend;
    return Key();
}

void typeKeys(Harness &h, std::initializer_list<Key> keys) {
    for (const Key &k : keys) {
        FCITX_ASSERT(h.key(k)) << "not consumed: " << k.toString();
    }
}

// The layout set on kunchai's item in the group; empty for none.
void setKunchaiLayout(Instance *instance, const std::string &layout) {
    auto group = instance->inputMethodManager().currentGroup();
    group.inputMethodList().clear();
    group.inputMethodList().push_back(InputMethodGroupItem("keyboard-us"));
    group.inputMethodList().push_back(
        InputMethodGroupItem("kunchai").setLayout(layout));
    group.setDefaultLayout("us");
    instance->inputMethodManager().setGroup(group);
}

// With the system's XKB group on a non-Latin layout, kunchai reads the main block of keys
// by position, as US QWERTY. A Latin layout (here Dvorak), and a keyboard that brings its
// own keymap (wtype), are read by keysym.
void testLayouts(Instance *instance, Harness &h) {
    auto *ic = h.ic();
    ic->setCapabilityFlags(kWayland);

    // Letters at the k, o, n positions compose kon whatever the Thai keysyms are, with
    // nothing typed before.
    typeKeys(h, {thK, thO, thN});
    FCITX_ASSERT(h.preedit() == "kon") << h.preedit();
    FCITX_ASSERT((h.rows() == Rows{"คน", "ก้น", "ค้น", "kon"}));
    h.expect("คน");
    FCITX_ASSERT(h.key("space"));
    h.assertIdle();

    // The 2 key gives a slash in the Thai group; it is still the digit 2: a tone while
    // typing, and row 2 once the highlight has moved.
    typeKeys(h, {thK, thO, thN, th2});
    FCITX_ASSERT(h.preedit() == "kon2") << h.preedit();
    FCITX_ASSERT(h.key("Down"));
    h.expect("ก้น");
    FCITX_ASSERT(h.key(th2));
    h.assertIdle();

    // Tones and rows are the same on both groups: each of these, typed on the US group and
    // then on the Thai group, gives the same preedit, rows and commit. ma4 and mai2dai2
    // stay in the buffer with their digits (the toy engine knows mai, not ma or dai), kon
    // Down 2 commits row 2, and kon5 commits the first row and the 5.
    struct SameOnBoth {
        const char *legends;
        const char *commit;
        const char *preedit;
        Rows rows;
    };
    for (const SameOnBoth &c : {
             SameOnBoth{"ma4", "", "ma4", {"ma4"}},
             SameOnBoth{"mai2dai2", "", "mai2dai2", {"ไม่", "ไหม", "ใหม่", "mai2dai2"}},
             SameOnBoth{"konD2", "ก้น", "", {}},
             SameOnBoth{"kon5", "คน5", "", {}},
         }) {
        for (const bool thaiGroup : {false, true}) {
            const std::string commit = c.commit;
            if (!commit.empty()) {
                h.expect(commit);
            }
            for (const char *l = c.legends; *l; l++) {
                FCITX_ASSERT(h.key(legendKey(*l, thaiGroup)))
                    << c.legends << (thaiGroup ? " (th)" : " (us)") << ": not consumed at " << *l;
            }
            FCITX_ASSERT(h.preedit() == c.preedit)
                << c.legends << (thaiGroup ? " (th): " : " (us): ") << h.preedit();
            FCITX_ASSERT(h.rows() == c.rows) << c.legends << (thaiGroup ? " (th)" : " (us)");
            if (*c.preedit) {
                FCITX_ASSERT(h.key("Escape"));
            }
            h.assertIdle();
        }
    }

    // Idle: a printable key the session passes on is committed as its US character, since
    // the application would read the forwarded keycode in the Thai group.
    h.expect(".");
    FCITX_ASSERT(h.key(thPeriod));
    h.expect("2");
    FCITX_ASSERT(h.key(th2));
    h.assertIdle();

    // Shift, and Caps Lock, on a letter give the capital; Shift on a digit its symbol.
    FCITX_ASSERT(h.key(thai(0x0e29, kCodeK, KeyState::Shift)));     // ษ
    FCITX_ASSERT(h.key(thai(0x0e19, kCodeO, KeyState::CapsLock)));  // น
    // Shift with Caps Lock on gives the small letter; Num Lock changes nothing.
    FCITX_ASSERT(h.key(
        thai(0x0e4c, kCodeN, KeyStates{KeyState::Shift, KeyState::CapsLock}))); // ์
    FCITX_ASSERT(h.key(thai(0x0e32, kCodeK, KeyState::NumLock)));    // า
    FCITX_ASSERT(h.preedit() == "KOnk") << h.preedit();
    h.expect("KOnk");
    FCITX_ASSERT(h.key("Shift+Return"));
    h.expect("!");
    FCITX_ASSERT(h.key(latin(FcitxKey_plus, kCode1, KeyState::Shift)));
    h.assertIdle();

    // A chord stays a chord, and is passed on.
    FCITX_ASSERT(!h.key(thai(0x0e32, kCodeK, KeyState::Ctrl)));
    // A key with AltGr goes by keysym, as the layout's own third character would, and says
    // nothing about the layout: after a Greek letter typed with it (QWERTZ has Ω on
    // AltGr+Shift+Q), the Thai 2 key is still read by position.
    FCITX_ASSERT(!h.key(thai(0x0e32, kCodeK, KeyState::Mod5)));
    FCITX_ASSERT(!h.key(latin(FcitxKey_Greek_OMEGA, kCodeQ,
                              KeyStates{KeyState::Shift, KeyState::Mod5})));
    h.assertIdle();
    h.expect("2");
    FCITX_ASSERT(h.key(th2));
    // Keycode 0 and keycodes outside the block (on-screen and virtual keyboards) go by
    // keysym, and a Latin letter from them leaves the guess as it was.
    FCITX_ASSERT(h.key(latin(FcitxKey_x, 0)));
    FCITX_ASSERT(h.preedit() == "x") << h.preedit();
    FCITX_ASSERT(h.key("Escape"));
    h.expect("2");
    FCITX_ASSERT(h.key(th2));
    // A full stop on the Escape key's keycode is a virtual keyboard's (wtype), and is passed
    // on. The next key of the real keyboard ends its run and is read by position at once.
    FCITX_ASSERT(!h.key(latin(FcitxKey_period, 9)));
    h.expect("2");
    FCITX_ASSERT(h.key(th2));

    // A compose sequence is read by position too: Multi_key, t, h.
    h.expect("ไทย");
    FCITX_ASSERT(h.key("Multi_key"));
    FCITX_ASSERT(h.key(thT));
    FCITX_ASSERT(h.key(thH));
    h.assertIdle();

    // Password fields are still left alone.
    ic->setCapabilityFlags(CapabilityFlags{CapabilityFlag::Password} | kWayland);
    FCITX_ASSERT(!h.key(thK));
    ic->setCapabilityFlags(kWayland);

    // A virtual keyboard with its own keymap: wtype gives each new key of a call the next
    // keycode up from the Escape key's, and a key it sent before the same keycode again.
    // Its keys are passed on as they are, also where a Thai layout has the same character
    // on that keycode, typed right after Thai-group keys: 12/05 (the slash on the 2 key's
    // keycode), Thai text (ภ and ถ on the 4 and 5 keys, as on Kedmanee), a date after a
    // BackSpace, 1/2 after a Return or a Tab, and สวัสดี.
    typeKeys(h, {thK});
    FCITX_ASSERT(h.key("Escape"));
    auto passed = [&h](std::initializer_list<std::pair<uint32_t, int>> keys) {
        for (const auto &[c, code] : keys) {
            // A character beyond ASCII by its code point; ASCII and named keys by keysym.
            const Key k = c >= 0x80 && c < 0xff00 ? thai(c, code)
                                                  : latin(static_cast<KeySym>(c), code);
            FCITX_ASSERT(!h.key(k)) << k.toString() << " at " << code;
        }
        h.assertIdle();
    };
    passed({{'1', 9}, {'2', 10}, {'/', 11}, {'0', 12}, {'5', 13}});
    passed({{0x0e01, 9}, {0x0e02, 10}, {0x0e07, 11}, {0x0e14, 12}, {0x0e20, 13},
            {0x0e16, 14}});
    passed({{FcitxKey_BackSpace, 9}, {'5', 10}, {'/', 11}, {'1', 12}, {'2', 13},
            {'/', 11}, {'2', 13}, {'0', 14}, {'2', 13}, {'6', 15}});
    passed({{FcitxKey_Return, 9}, {'1', 10}, {'/', 11}, {'2', 12}});
    passed({{FcitxKey_Tab, 9}, {'1', 10}, {'/', 11}, {'2', 12}});
    passed({{0x0e2a, 9}, {0x0e27, 10}, {0x0e31, 11}, {0x0e2a, 9}, {0x0e14, 12},
            {0x0e35, 13}});
    // The first key of the real keyboard after it ends the run and is read by position.
    h.expect("2");
    FCITX_ASSERT(h.key(th2));
    // กขคกงภ: the second ก, on keycode 9 again, may be the first key of a new call, but the
    // run it came from is kept too, so ง and ภ after it (ภ on the 4 key's keycode, where
    // Kedmanee has it) are still that run's.
    passed({{0x0e01, 9}, {0x0e02, 10}, {0x0e04, 11}, {0x0e01, 9}, {0x0e07, 12},
            {0x0e20, 13}});
    // The keys of a run say nothing about the layout: after Russian text from wtype (да,
    // with а on the 1 key's keycode), the Thai 3 key's minus is still read by position.
    passed({{0x0434, 9}, {0x0430, 10}});
    h.expect("3");
    FCITX_ASSERT(h.key(latin(FcitxKey_minus, kCode3)));
    // A new call that starts with the same key as the last one: its next keys are its own.
    passed({{0x0e2a, 9}, {0x0e27, 10}});
    passed({{0x0e2a, 9}, {0x0e45, 10}, {'/', 11}});
    typeKeys(h, {thK, thO, thN});
    h.expect("คน");
    FCITX_ASSERT(h.key("space"));
    // What cannot be told apart: a key on the keycode after the run's last one is taken for
    // the virtual keyboard's next key, and so is that key again.
    passed({{0x0e2a, 9}, {0x0e27, 10}});
    FCITX_ASSERT(!h.key(th2));
    FCITX_ASSERT(!h.key(th2));
    typeKeys(h, {thK});
    FCITX_ASSERT(h.preedit() == "k") << h.preedit();
    FCITX_ASSERT(h.key("Escape"));
    // A real keyboard has only Escape on keycode 9, or Caps Lock with caps:swapescape.
    // Neither starts a run: the 1 key after them, Kedmanee ๅ on keycode 10, is still the
    // real keyboard's.
    for (const Key &k : {latin(FcitxKey_Escape, 9), latin(FcitxKey_Caps_Lock, 9)}) {
        FCITX_ASSERT(!h.key(k)) << k.toString();
        h.expect("1");
        FCITX_ASSERT(h.key(thai(0x0e45, kCode1)));
    }
    // Nor does Insert: Omarchy's emoji picker and clipboard history send Shift+Insert on
    // keycode 9 and stop, and the 1 key pressed right after a paste is the real keyboard's.
    for (const Key &k :
         {latin(FcitxKey_Insert, 9, KeyState::Shift), latin(FcitxKey_Insert, 9)}) {
        FCITX_ASSERT(!h.key(k)) << k.toString();
        h.expect("1");
        FCITX_ASSERT(h.key(thai(0x0e45, kCode1)));
    }
    // Every other key there is the first key of a wtype call, whatever it is: a modifier
    // key (voxtype's wtype -P Shift_L -p Shift_L), a letter with Ctrl, Tab with Alt, Return.
    // The Thai text after it is passed on as sent, also ภ and ถ on the 4 and 5 keys'
    // keycodes, where Kedmanee has them.
    for (const Key &k :
         {latin(FcitxKey_Shift_L, 9), latin(FcitxKey_a, 9, KeyState::Ctrl),
          latin(FcitxKey_Tab, 9, KeyState::Alt), latin(FcitxKey_Return, 9)}) {
        FCITX_ASSERT(!h.key(k)) << k.toString();
        passed({{0x0e02, 10}, {0x0e31, 11}, {0x0e1a, 12}, {0x0e20, 13}, {0x0e16, 14}});
        h.expect("2");
        FCITX_ASSERT(h.key(th2));
    }
    // A modifier key on any other keycode is not looked at and ends nothing: Shift pressed
    // on the real keyboard while wtype is typing leaves the rest of the call alone.
    passed({{0x0e02, 9}, {0x0e31, 10}, {0x0e1a, 11}, {0x0e23, 12}});
    FCITX_ASSERT(!h.key(latin(FcitxKey_Shift_L, 50)));
    passed({{0x0e20, 13}, {0x0e16, 14}});
    h.expect("2");
    FCITX_ASSERT(h.key(th2));
    // A key release is not looked at either: a key of the real keyboard let go while wtype
    // is typing (a push-to-talk key) leaves the rest of the call alone.
    passed({{0x0e02, 9}, {0x0e31, 10}, {0x0e1a, 11}, {0x0e23, 12}});
    h.release(thK);
    passed({{0x0e20, 13}, {0x0e16, 14}});
    h.expect("2");
    FCITX_ASSERT(h.key(th2));
    // A Thai character on a key where no Thai layout has it (ก on the 1 key's keycode) leaves
    // reading by position on: the 2 key after it is still 2. (Below: nor does it turn it on.)
    FCITX_ASSERT(!h.key(thai(0x0e01, kCode1)));
    h.expect("2");
    FCITX_ASSERT(h.key(th2));
    // What a run costs: it has no end in time, so after a call of one key (here Return) the
    // 1 key, the next keycode, is taken for the next key of that call and gives ๅ. Any
    // other key is read right.
    FCITX_ASSERT(!h.key(latin(FcitxKey_Return, 9)));
    FCITX_ASSERT(!h.key(thai(0x0e45, kCode1)));
    typeKeys(h, {thK});
    FCITX_ASSERT(h.preedit() == "k") << h.preedit();
    FCITX_ASSERT(h.key("Escape"));
    h.assertIdle();

    // Other scripts go by keysym, as they always did: the Russian keys for привет, a Greek
    // and a Hebrew letter, and the Russian full stop on the slash key are passed on.
    for (const Key &k :
         {thai(0x043f, 42), thai(0x0440, kCodeH), thai(0x0438, 56), thai(0x0432, 40),
          thai(0x0435, kCodeT), thai(0x0442, kCodeN), thai(0x03b1, kCodeA),
          thai(0x05e9, kCodeA), latin(FcitxKey_period, kCodeSlash)}) {
        FCITX_ASSERT(!h.key(k)) << k.toString();
    }
    h.assertIdle();
    // A Cyrillic letter says the layout is not Thai, as a Latin letter does: the Russian
    // Shift+2 `"`, which Pattachote also has there, is passed on as it is.
    FCITX_ASSERT(!h.key(latin(FcitxKey_quotedbl, kCode2, KeyState::Shift)));

    // A layout set on kunchai's item: fcitx converts the key itself (the Thai key at the US
    // v position is Dvorak k), and kunchai takes it as it is.
    setKunchaiLayout(instance, "us-dvorak");
    instance->setCurrentInputMethod(ic, "kunchai", false);
    typeKeys(h, {thai(0x0e2d, kCodeV), thai(0x0e2b, kCodeS), thai(0x0e2a, kCodeL)});
    FCITX_ASSERT(h.preedit() == "kon") << h.preedit();
    // Down with its keycode: fcitx looks the key up again in the item's layout.
    FCITX_ASSERT(h.key(latin(FcitxKey_Down, kCodeDown)));
    h.expect("ก้น");
    FCITX_ASSERT(h.key(th2));
    // A Thai layout on the item: fcitx turns the US keys into Thai ones itself. kunchai
    // does not read them back by position, so fcitx types them as Thai (it commits the
    // character of a converted key no engine took).
    setKunchaiLayout(instance, "th");
    instance->setCurrentInputMethod(ic, "kunchai", false);
    for (const auto &[k, typed] :
         {std::pair<Key, const char *>{latin(FcitxKey_k, kCodeK), "า"},
          {latin(FcitxKey_o, kCodeO), "น"},
          {latin(FcitxKey_n, kCodeN), "ื"}}) {
        h.expect(typed);
        FCITX_ASSERT(h.key(k)) << k.toString();
        h.assertIdle();
    }
    // A layout on the item that is the group's own is no conversion: read by position.
    setKunchaiLayout(instance, "us");
    instance->setCurrentInputMethod(ic, "kunchai", false);
    typeKeys(h, {thK, thO, thN});
    FCITX_ASSERT(h.preedit() == "kon") << h.preedit();
    FCITX_ASSERT(h.key("Escape"));
    setKunchaiLayout(instance, "");
    instance->setCurrentInputMethod(ic, "kunchai", false);

    // Pattachote: its k, o, n keys give น ว ค.
    typeKeys(h, {thai(0x0e19, kCodeK), thai(0x0e27, kCodeO), thai(0x0e04, kCodeN)});
    FCITX_ASSERT(h.preedit() == "kon") << h.preedit();
    FCITX_ASSERT(h.key("Escape"));
    // TIS-820.2538: its 1 key gives ฿, where Kedmanee has ๅ and Pattachote an equals sign.
    h.expect("1");
    FCITX_ASSERT(h.key(thai(0x0e3f, kCode1)));

    // Dvorak: the US c, s, l positions give k, o, n. A letter of a Latin layout means the
    // layout is read by keysym, so the slash on the [ key is not taken for that key's
    // US character.
    typeKeys(h, {latin(FcitxKey_k, kCodeC), latin(FcitxKey_o, kCodeS),
                 latin(FcitxKey_n, kCodeL)});
    FCITX_ASSERT(h.preedit() == "kon") << h.preedit();
    h.expect("คน");
    FCITX_ASSERT(h.key("space"));
    FCITX_ASSERT(!h.key(latin(FcitxKey_slash, kCodeLeftBracket)));
    // A Latin layout's digit key that is not a digit (AZERTY's & on the 1 key) types.
    FCITX_ASSERT(!h.key(latin(FcitxKey_ampersand, kCode1)));
    // AltGr gives Greek letters on most European layouts (QWERTZ: Ω on AltGr+Shift+Q);
    // they do not make the layout non-Latin, so the minus key after it stays a minus, and
    // Shift+X stays a capital where Kedmanee gives a parenthesis.
    FCITX_ASSERT(!h.key(latin(FcitxKey_Greek_OMEGA, kCodeQ,
                              KeyStates{KeyState::Shift, KeyState::Mod5})));
    FCITX_ASSERT(!h.key(latin(FcitxKey_minus, kCodeSlash)));
    FCITX_ASSERT(!h.key(latin(FcitxKey_parenright, kCodeX, KeyState::Shift)));
    h.assertIdle();
    // Dvorak's punctuation where US and Thai have none (/ = [ on the [ ] - keys) does not
    // hide the first Thai-group letter after a switch.
    FCITX_ASSERT(!h.key(latin(FcitxKey_equal, kCodeLeftBracket + 1)));
    FCITX_ASSERT(!h.key(latin(FcitxKey_bracketleft, kCodeMinus)));
    typeKeys(h, {thK});
    FCITX_ASSERT(h.preedit() == "k") << h.preedit();
    FCITX_ASSERT(h.key("Escape"));

    // Other input methods are not changed: keyboard-us passes the Thai keys on. What was
    // typed there still tells kunchai the layout: a Latin letter in kunchai turned reading
    // by position off, the Thai letter under keyboard-us turns it on again, so the minus
    // on the 3 key after the switch back is read by position.
    FCITX_ASSERT(h.key(usQ));
    FCITX_ASSERT(h.key("Escape"));
    instance->setCurrentInputMethod(ic, "keyboard-us", false);
    FCITX_ASSERT(!h.key(thK));
    FCITX_ASSERT(!h.key(th2));
    instance->setCurrentInputMethod(ic, "kunchai", false);
    h.expect("3");
    FCITX_ASSERT(h.key(latin(FcitxKey_minus, kCode3)));
    h.assertIdle();
    // The guess belongs to the keyboard: another field, focused after Thai-group typing in
    // this one, reads the 2 key's slash by position too.
    auto *frontend = instance->addonManager().addon("testfrontend");
    const ICUUID other =
        frontend->call<ITestFrontend::createInputContext>("testkunchai-2");
    {
        Harness h2(instance, frontend, other);
        ic->focusOut();
        h2.ic()->setCapabilityFlags(kWayland);
        h2.ic()->focusIn();
        instance->setCurrentInputMethod(h2.ic(), "kunchai", false);
        h2.expect("2");
        FCITX_ASSERT(h2.key(th2));
        h2.ic()->focusOut();
    }
    frontend->call<ITestFrontend::destroyInputContext>(other);
    ic->focusIn();
    instance->setCurrentInputMethod(ic, "kunchai", false);

    // The accepted limit: after a Latin letter, the Thai 2 key's slash is passed on as it
    // is, since wtype puts a slash on that keycode too (12/05 gives it keycode 11).
    FCITX_ASSERT(h.key(usQ));
    FCITX_ASSERT(h.key("Escape"));
    FCITX_ASSERT(!h.key(th2));
    // A Thai character on a key where no Thai layout has it (ก on the 1 key's keycode, as a
    // virtual keyboard can send it) does not turn reading by position on: the slash after
    // it is still passed on.
    FCITX_ASSERT(!h.key(thai(0x0e01, kCode1)));
    FCITX_ASSERT(!h.key(th2));
    // A minus on the minus key is a minus.
    FCITX_ASSERT(!h.key(latin(FcitxKey_minus, kCodeMinus)));
}

// With no Thai layout to compile (no xkeyboard-config), the addon still loads and every key
// goes by keysym, as before kunchai read keys by position.
void testNoLayouts(Harness &h) {
    h.ic()->setCapabilityFlags(kWayland);
    FCITX_ASSERT(!h.key(thK));
    FCITX_ASSERT(!h.key(th2));
    h.type("kon");
    h.expect("คน");
    FCITX_ASSERT(h.key("space"));
    h.assertIdle();
}

void scheduleTest(Instance *instance, bool noLayouts) {
    instance->eventDispatcher().schedule([instance, noLayouts]() {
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

        if (noLayouts) {
            testNoLayouts(h);
        } else {
            testKeys(h);
            testLabels(h);
            testFocusAndReset(instance, h);
            testCompose(h);
            testLayouts(instance, h);
        }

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

// testkunchai [--no-layouts]
int main(int argc, char **argv) {
    prctl(PR_SET_DUMPABLE, 0);
    std::signal(SIGABRT, exitOnAbort);
    const bool noLayouts =
        argc > 1 && std::string_view(argv[1]) == "--no-layouts";

    // The test's own home, data home and compose file, under the build tree. libxkbcommon
    // also reads layouts from the home (~/.config/xkb, ~/.xkb), so a developer's own
    // layouts stay out of the test.
    const std::string home = TESTING_BINARY_DIR "/test/home";
    std::filesystem::remove_all(home);
    std::filesystem::create_directories(home);
    setenv("HOME", home.c_str(), 1);
    setenv("XDG_CONFIG_HOME", (home + "/.config").c_str(), 1);
    setenv("XDG_DATA_HOME", home.c_str(), 1);
    if (noLayouts) {
        // An empty directory: libxkbcommon falls back to the system's when it is missing.
        const std::string noXkb = home + "/no-xkb";
        std::filesystem::create_directories(noXkb);
        setenv("XKB_CONFIG_ROOT", noXkb.c_str(), 1);
        setenv("XKB_CONFIG_EXTRA_PATH", noXkb.c_str(), 1);
    }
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
    char *args[] = {arg0, arg1, arg2};
    Log::setLogRule("default=3,kunchai=5");
    Instance instance(FCITX_ARRAY_SIZE(args), args);
    instance.addonManager().registerDefaultLoader(nullptr);
    scheduleTest(&instance, noLayouts);
    instance.exec();
    return 0;
}
