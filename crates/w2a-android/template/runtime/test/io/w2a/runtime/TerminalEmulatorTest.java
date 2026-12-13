/*
 * Tests de TerminalEmulator sur la JVM de l'hôte (aucune dépendance Android).
 * Lancés par `cargo test -p w2a-android` (si un JDK est présent) ou à la main :
 *   javac -d out TerminalEmulator.java TerminalEmulatorTest.java && java -cp out io.w2a.runtime.TerminalEmulatorTest
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
package io.w2a.runtime;

import java.io.ByteArrayOutputStream;
import java.nio.charset.StandardCharsets;

public final class TerminalEmulatorTest {
    private static int passed, failed;

    private static void check(String name, boolean ok, String detail) {
        if (ok) {
     passed++;
        } else {
            failed++;
     System.out.println("ÉCHEC " + name + " : " + detail);
        }
    }

    private static void eq(String name, Object expected, Object actual) {
        check(name, expected.equals(actual), "attendu <" + expected + ">, obtenu <" + actual + ">");
    }

    public static void main(String[] args) {
        plainTextAndWrap();
        carriageReturnAndLineFeed();
 sgrColors();
        rawModeIgnoresColors();
 cursorPositionAndErase();
 scrollIntoScrollback();
        altScreenRestoresMain();
        utf8SplitAcrossFeeds();
        statusReports();
 scrollRegionAndInsertDelete();
        resizeKeepsCursorVisible();
 unknownSequencesAreSwallowed();
        System.out.println("TerminalEmulatorTest : " + passed + " réussi(s), " + failed + " échec(s)");
        if (failed > 0) System.exit(1);
    }

    static void plainTextAndWrap() {
        TerminalEmulator t = new TerminalEmulator(3, 5, true, 10);
 t.feed("abcdefg");
        eq("wrap.l0", "abcde", t.getLineText(0));
 eq("wrap.l1", "fg", t.getLineText(1));
        eq("wrap.col", 2, t.getCursorCol());
        // Retour différé : écrire exactement la largeur ne descend pas tout de suite.
 TerminalEmulator u = new TerminalEmulator(3, 5, true, 10);
        u.feed("abcde");
        eq("wrap.pending.row", 0, u.getCursorRow());
    }

    static void carriageReturnAndLineFeed() {
        TerminalEmulator t = new TerminalEmulator(3, 10, true, 10);
        t.feed("hello\r\nworld\rW");
        eq("crlf.l0", "hello", t.getLineText(0));
        eq("crlf.l1", "World", t.getLineText(1));
    }

    static void sgrColors() {
 TerminalEmulator t = new TerminalEmulator(2, 20, true, 0);
        t.feed("\033[31mR\033[0mN\033[1;38;5;196mX\033[48;2;1;2;3mY");
 TerminalEmulator.Row r = t.getRow(0);
        eq("sgr.red", TerminalEmulator.PALETTE16[1], r.fg[0]);
 eq("sgr.reset", TerminalEmulator.COLOR_DEFAULT, r.fg[1]);
 eq("sgr.256", 0xFFFF0000, r.fg[2]);
        check("sgr.bold", (r.attr[2] & TerminalEmulator.ATTR_BOLD) != 0, "gras absent");
 eq("sgr.truecolor", 0xFF010203, r.bg[3]);
    }

    static void rawModeIgnoresColors() {
 TerminalEmulator t = new TerminalEmulator(2, 20, false, 0);
        t.feed("\033[32mvert\033[0m");
 eq("raw.text", "vert", t.getLineText(0));
 eq("raw.fg", TerminalEmulator.COLOR_DEFAULT, t.getRow(0).fg[0]);
    }

    static void cursorPositionAndErase() {
        TerminalEmulator t = new TerminalEmulator(4, 10, true, 0);
 t.feed("1111111111\r\n2222222222\r\n3333333333");
        t.feed("\033[2;4H");
 eq("cup.row", 1, t.getCursorRow());
        eq("cup.col", 3, t.getCursorCol());
        t.feed("\033[K");
        eq("el.0", "222", t.getLineText(1));
 t.feed("\033[2J");
        eq("ed.2", "", t.getLineText(0));
 eq("ed.2.l2", "", t.getLineText(2));
    }

    static void scrollIntoScrollback() {
        TerminalEmulator t = new TerminalEmulator(2, 10, true, 5);
        t.feed("a\r\nb\r\nc\r\nd");
        eq("scroll.l0", "c", t.getLineText(0));
        eq("scroll.l1", "d", t.getLineText(1));
        eq("scroll.size", 2, t.getScrollbackSize());
        eq("scroll.last", "b", t.getLineText(-1));
        eq("scroll.first", "a", t.getLineText(-2));
    }

    static void altScreenRestoresMain() {
        TerminalEmulator t = new TerminalEmulator(3, 10, true, 5);
 t.feed("principal");
        t.feed("\033[?1049h\033[Hplein ecran");
        check("alt.on", t.isAltScreen(), "écran alternatif inactif");
 eq("alt.text", "plein ecra", t.getLineText(0));
        t.feed("\033[?1049l");
        eq("alt.restored", "principal", t.getLineText(0));
        eq("alt.cursor", 9, t.getCursorCol());
    }

    static void utf8SplitAcrossFeeds() {
        TerminalEmulator t = new TerminalEmulator(1, 10, true, 0);
 byte[] b = "é→".getBytes(StandardCharsets.UTF_8); // 2 + 3 octets
 t.feed(b, 0, 1);
        t.feed(b, 1, 3);
        t.feed(b, 4, 1);
 eq("utf8.split", "é→", t.getLineText(0));
    }

    static void statusReports() {
        TerminalEmulator t = new TerminalEmulator(5, 10, true, 0);
 final ByteArrayOutputStream out = new ByteArrayOutputStream();
        t.setResponder(data -> out.write(data, 0, data.length));
        t.feed("\033[3;5H\033[6n\033[c");
        eq("dsr+da", "\033[3;5R\033[?6c", new String(out.toByteArray(), StandardCharsets.UTF_8));
    }

    static void scrollRegionAndInsertDelete() {
        TerminalEmulator t = new TerminalEmulator(4, 5, true, 10);
        t.feed("A\r\nB\r\nC\r\nD");
 t.feed("\033[2;3r");          // région lignes 2–3
 t.feed("\033[3;1H\n");        // LF en bas de région : défile la région seulement
        eq("region.l0", "A", t.getLineText(0));
 eq("region.l1", "C", t.getLineText(1));
        eq("region.l2", "", t.getLineText(2));
 eq("region.l3", "D", t.getLineText(3));
        eq("region.noHistory", 0, t.getScrollbackSize());
        t.feed("\033[r\033[1;1Hxyz\033[1;2H\033[P");
 eq("dch", "xz", t.getLineText(0));
        t.feed("\033[1;1H\033[2@");
        eq("ich", "  xz", t.getLineText(0));
    }

    static void resizeKeepsCursorVisible() {
        TerminalEmulator t = new TerminalEmulator(4, 10, true, 10);
        t.feed("1\r\n2\r\n3\r\n4");
 t.resize(2, 6);
        eq("resize.rows", 2, t.getRows());
 eq("resize.cursor", 1, t.getCursorRow());
        eq("resize.l1", "4", t.getLineText(1));
        eq("resize.history", "2", t.getLineText(-1));
    }

    static void unknownSequencesAreSwallowed() {
 TerminalEmulator t = new TerminalEmulator(1, 20, true, 0);
        t.feed("a\033]0;titre\007b\033[?2004hc\033(Bd\033[5zq");
        eq("unknown", "abcdq", t.getLineText(0));
    }
}
