/*
 * Windows-to-android-cli — runtime Android embarqué dans chaque APK générée.
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
package io.w2a.runtime;

import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;

/**
 * Émulateur de terminal minimal (sous-ensemble VT100/xterm), volontairement sans
 * aucune dépendance Android : il est compilé et testé sur la JVM de l'hôte
 * (voir TerminalEmulatorTest), puis réutilisé tel quel dans l'APK.
 *
 * Couvert : UTF-8 (BMP), CR/LF/BS/TAB, retour à la ligne différé, couleurs SGR
 * (16, 256, truecolor), gras/souligné/inverse, déplacements et effacements du
 * curseur, régions de défilement, insertion/suppression de lignes et de caractères,
 * écran alternatif (?1049), visibilité du curseur, rapports DSR/DA (requis par
 * crossterm, ncurses).
 *
 * Non couvert (limites documentées) : caractères hors BMP et double largeur, jeux de
 * caractères DEC, souris, tabulations personnalisées.
 */
public final class TerminalEmulator {

    /** Couleur « par défaut » (le thème décide). Hors de l'espace ARGB opaque. */
    public static final int COLOR_DEFAULT = 0x01000000;

    public static final byte ATTR_BOLD = 1;
    public static final byte ATTR_UNDERLINE = 2;
    public static final byte ATTR_INVERSE = 4;
    public static final byte ATTR_DIM = 8;

    /** Palette 16 couleurs accordée au thème « établi » de w2a (contraste ≥ 4.5 sur le fond). */
    public static final int[] PALETTE16 = {
 0xFF1B1F1D, 0xFFE5534B, 0xFF57C785, 0xFFE3B341, 0xFF539BF5, 0xFFC69CF4, 0xFF39C5CF, 0xFFC9D1D9,
        0xFF6E7A73, 0xFFFF7B72, 0xFF7EE2A8, 0xFFF2CC60, 0xFF79B8FF, 0xFFDCBDFB, 0xFF56D4DD, 0xFFF0F6FC,
    };

    /** Réponses que le terminal doit renvoyer au programme (DSR, DA). */
    public interface Responder {
        void respond(byte[] data);
    }

    /** Une ligne d'écran. Les tableaux ont tous la même longueur. */
    public static final class Row {
        public final char[] text;
        public final int[] fg;
 public final int[] bg;
        public final byte[] attr;

        Row(int cols, int bgColor) {
            text = new char[cols];
     fg = new int[cols];
     bg = new int[cols];
     attr = new byte[cols];
     clear(0, cols, bgColor);
        }

        void clear(int from, int to, int bgColor) {
     for (int i = Math.max(0, from); i < Math.min(to, text.length); i++) {
         text[i] = ' ';
         fg[i] = COLOR_DEFAULT;
  bg[i] = bgColor;
  attr[i] = 0;
     }
        }

 Row resized(int cols) {
     Row r = new Row(cols, COLOR_DEFAULT);
     int n = Math.min(cols, text.length);
            System.arraycopy(text, 0, r.text, 0, n);
     System.arraycopy(fg, 0, r.fg, 0, n);
     System.arraycopy(bg, 0, r.bg, 0, n);
            System.arraycopy(attr, 0, r.attr, 0, n);
     return r;
        }

 /** Texte de la ligne sans les espaces finaux (tests, copier). */
        public String trimmed() {
     int end = text.length;
     while (end > 0 && text[end - 1] == ' ') end--;
     return new String(text, 0, end);
 }
    }

    private static final int S_GROUND = 0, S_ESC = 1, S_CSI = 2, S_OSC = 3, S_OSC_ESC = 4, S_CHARSET = 5;
    private static final int MAX_PARAM = 9999;

    private final boolean colors;
    private final int maxScrollback;
    private final ArrayList<Row> scrollback = new ArrayList<>();
    private Responder responder;

    private int rows, cols;
    private Row[] screen;
    private Row[] mainScreen; // écran principal mis de côté pendant l'écran alternatif
    private boolean altScreen;

    private int curR, curC, savedR, savedC;
    private boolean wrapPending, cursorVisible = true;
    private int fg = COLOR_DEFAULT, bg = COLOR_DEFAULT;
    private byte attr;
    private int top, bottom; // région de défilement, bornes incluses

    private int state = S_GROUND;
    private final int[] params = new int[16];
    private int nParams;
    private char privateMarker;
    private int utf8Remaining, utf8Code;
    private long revision;

    /**
     * @param colors false = rendu « raw » : séquences comprises mais couleurs ignorées
     * @param maxScrollback nombre de lignes conservées au-dessus de l'écran
     */
    public TerminalEmulator(int rows, int cols, boolean colors, int maxScrollback) {
        this.rows = Math.max(1, rows);
        this.cols = Math.max(1, cols);
 this.colors = colors;
        this.maxScrollback = Math.max(0, maxScrollback);
        this.screen = newScreen(this.rows, this.cols);
        this.top = 0;
 this.bottom = this.rows - 1;
    }

    public synchronized void setResponder(Responder r) {
 this.responder = r;
    }

    // ───────────────────────────── Entrée ─────────────────────────────

    public void feed(String s) {
        byte[] b = s.getBytes(StandardCharsets.UTF_8);
        feed(b, 0, b.length);
    }

    /** Décodage UTF-8 incrémental : une séquence peut être coupée entre deux appels. */
    public synchronized void feed(byte[] b, int off, int len) {
 for (int i = off; i < off + len; i++) {
     int x = b[i] & 0xFF;
     if (utf8Remaining > 0) {
         if ((x & 0xC0) == 0x80) {
      utf8Code = (utf8Code << 6) | (x & 0x3F);
      if (--utf8Remaining == 0) process(utf8Code);
      continue;
         }
  utf8Remaining = 0;
  process(0xFFFD);
     }
     if (x < 0x80) {
         process(x);
     } else if ((x & 0xE0) == 0xC0) {
  utf8Code = x & 0x1F;
         utf8Remaining = 1;
     } else if ((x & 0xF0) == 0xE0) {
  utf8Code = x & 0x0F;
         utf8Remaining = 2;
     } else if ((x & 0xF8) == 0xF0) {
         utf8Code = x & 0x07;
         utf8Remaining = 3;
     } else {
  process(0xFFFD);
     }
 }
        revision++;
    }

    private void process(int c) {
        switch (state) {
     case S_GROUND: ground(c); break;
     case S_ESC: escape(c); break;
            case S_CSI: csi(c); break;
     case S_OSC:
         if (c == 7) state = S_GROUND;
         else if (c == 27) state = S_OSC_ESC;
  break;
     case S_OSC_ESC:
     case S_CHARSET:
     default:
  state = S_GROUND;
  break;
        }
    }

    private void ground(int c) {
 switch (c) {
     case 7: return;
            case 8:
         if (curC > 0) curC--;
  wrapPending = false;
         return;
     case 9:
  curC = Math.min(cols - 1, (curC / 8 + 1) * 8);
  wrapPending = false;
         return;
     case 10: case 11: case 12:
         lineFeed();
  return;
     case 13:
         curC = 0;
         wrapPending = false;
  return;
     case 27:
         state = S_ESC;
  return;
     default:
  if (c < 32 || c == 127) return;
  put(c);
        }
    }

    private void put(int c) {
        if (wrapPending) {
     curC = 0;
     lineFeed();
     wrapPending = false;
        }
 Row row = screen[curR];
        row.text[curC] = c > 0xFFFF ? '\uFFFD' : (char) c;
        row.fg[curC] = fg;
        row.bg[curC] = bg;
        row.attr[curC] = attr;
 if (curC == cols - 1) wrapPending = true;
        else curC++;
    }

    private void lineFeed() {
 if (curR == bottom) scrollUp(1);
 else if (curR < rows - 1) curR++;
    }

    private void scrollUp(int n) {
        for (int k = 0; k < n; k++) {
            Row gone = screen[top];
     if (top == 0 && !altScreen && maxScrollback > 0) {
         scrollback.add(gone);
         if (scrollback.size() > maxScrollback) scrollback.remove(0);
     }
     System.arraycopy(screen, top + 1, screen, top, bottom - top);
            screen[bottom] = new Row(cols, bg);
        }
    }

    private void scrollDown(int n) {
        for (int k = 0; k < n; k++) {
     System.arraycopy(screen, top, screen, top + 1, bottom - top);
     screen[top] = new Row(cols, bg);
        }
    }

    private void escape(int c) {
 state = S_GROUND;
 switch (c) {
     case '[':
         state = S_CSI;
  nParams = 0;
         privateMarker = 0;
         Arrays.fill(params, 0);
         return;
     case ']': state = S_OSC; return;
     case '(': case ')': case '*': case '+': state = S_CHARSET; return;
     case '7': saveCursor(); return;
            case '8': restoreCursor(); return;
     case 'D': lineFeed(); return;
            case 'E': curC = 0; lineFeed(); return;
     case 'M':
  if (curR == top) scrollDown(1);
  else if (curR > 0) curR--;
         return;
     case 'c': reset(); return;
     default: return;
 }
    }

    private void csi(int c) {
        if (c >= '0' && c <= '9') {
     if (nParams == 0) nParams = 1;
     int i = nParams - 1;
     params[i] = Math.min(params[i] * 10 + (c - '0'), MAX_PARAM);
            return;
        }
        if (c == ';' || c == ':') {
     if (nParams == 0) nParams = 1;
     if (nParams < params.length) nParams++;
     return;
 }
        if (c == '?' || c == '>' || c == '=' || c == '!') {
            privateMarker = (char) c;
     return;
        }
        if (c == 27) {
     state = S_ESC;
     return;
        }
        if (c < 0x20) {
     ground(c); // contrôles exécutés au milieu d'une séquence (comportement xterm)
     return;
 }
        if (c <= 0x2F) return; // octets intermédiaires ignorés
 state = S_GROUND;
        dispatchCsi(c);
    }

    private int param(int i, int def) {
        int v = i < nParams ? params[i] : 0;
 return v == 0 ? def : v;
    }

    private void dispatchCsi(int c) {
        wrapPending = false;
 switch (c) {
            case 'A': curR = Math.max(0, curR - param(0, 1)); break;
            case 'B': curR = Math.min(rows - 1, curR + param(0, 1)); break;
            case 'C': curC = Math.min(cols - 1, curC + param(0, 1)); break;
            case 'D': curC = Math.max(0, curC - param(0, 1)); break;
            case 'E': curR = Math.min(rows - 1, curR + param(0, 1)); curC = 0; break;
     case 'F': curR = Math.max(0, curR - param(0, 1)); curC = 0; break;
     case 'G': case '`': curC = clamp(param(0, 1) - 1, cols); break;
     case 'd': curR = clamp(param(0, 1) - 1, rows); break;
     case 'H': case 'f':
         curR = clamp(param(0, 1) - 1, rows);
  curC = clamp(param(1, 1) - 1, cols);
  break;
            case 'J': eraseDisplay(param(0, 0)); break;
     case 'K': eraseLine(param(0, 0)); break;
     case 'L': insertLines(param(0, 1)); break;
     case 'M': deleteLines(param(0, 1)); break;
     case '@': insertChars(param(0, 1)); break;
     case 'P': deleteChars(param(0, 1)); break;
     case 'X': screen[curR].clear(curC, curC + param(0, 1), bg); break;
     case 'S': scrollUp(Math.min(param(0, 1), rows)); break;
     case 'T': scrollDown(Math.min(param(0, 1), rows)); break;
     case 'm': sgr(); break;
     case 'r': {
         int t = param(0, 1) - 1, b = param(1, rows) - 1;
  if (t < b && b < rows) {
      top = t;
      bottom = b;
  } else {
      top = 0;
      bottom = rows - 1;
         }
         curR = 0;
  curC = 0;
  break;
     }
     case 's': if (privateMarker == 0) saveCursor(); break;
            case 'u': restoreCursor(); break;
     case 'h': case 'l': setModes(c == 'h'); break;
     case 'n':
  if (param(0, 0) == 6) respond("\033[" + (curR + 1) + ";" + (curC + 1) + "R");
         else if (param(0, 0) == 5) respond("\033[0n");
  break;
     case 'c':
         if (privateMarker == 0) respond("\033[?6c");
  break;
     default:
         break; // séquence inconnue : ignorée silencieusement, comme xterm
        }
    }

    private void setModes(boolean on) {
        if (privateMarker != '?') return;
        for (int i = 0; i < Math.max(1, nParams); i++) {
     switch (params[i]) {
         case 25: cursorVisible = on; break;
  case 47: case 1047: case 1049: setAltScreen(on); break;
         default: break;
            }
        }
    }

    private void sgr() {
 if (nParams == 0) {
     resetAttrs();
     return;
 }
        for (int i = 0; i < nParams; i++) {
     int p = params[i];
     if (p == 0) resetAttrs();
     else if (p == 1) attr |= ATTR_BOLD;
     else if (p == 2) attr |= ATTR_DIM;
     else if (p == 4) attr |= ATTR_UNDERLINE;
     else if (p == 7) attr |= ATTR_INVERSE;
     else if (p == 22) attr &= ~(ATTR_BOLD | ATTR_DIM);
            else if (p == 24) attr &= ~ATTR_UNDERLINE;
            else if (p == 27) attr &= ~ATTR_INVERSE;
     else if (p >= 30 && p <= 37) fg = color(PALETTE16[p - 30]);
     else if (p == 39) fg = COLOR_DEFAULT;
     else if (p >= 40 && p <= 47) bg = color(PALETTE16[p - 40]);
     else if (p == 49) bg = COLOR_DEFAULT;
     else if (p >= 90 && p <= 97) fg = color(PALETTE16[p - 90 + 8]);
     else if (p >= 100 && p <= 107) bg = color(PALETTE16[p - 100 + 8]);
     else if ((p == 38 || p == 48) && i + 1 < nParams) {
  int value;
  if (params[i + 1] == 5 && i + 2 < nParams) {
      value = color256(params[i + 2]);
      i += 2;
  } else if (params[i + 1] == 2 && i + 4 < nParams) {
      value = 0xFF000000 | (clampByte(params[i + 2]) << 16) | (clampByte(params[i + 3]) << 8) | clampByte(params[i + 4]);
      i += 4;
         } else {
      continue;
         }
         if (p == 38) fg = color(value);
         else bg = color(value);
     }
        }
    }

    private int color(int argb) {
 return colors ? argb : COLOR_DEFAULT;
    }

    static int color256(int n) {
 if (n < 16) return PALETTE16[Math.max(0, n)];
        if (n < 232) {
            int[] lv = {0, 95, 135, 175, 215, 255};
     n -= 16;
     return 0xFF000000 | (lv[n / 36] << 16) | (lv[(n / 6) % 6] << 8) | lv[n % 6];
        }
        int g = 8 + (Math.min(n, 255) - 232) * 10;
        return 0xFF000000 | (g << 16) | (g << 8) | g;
    }

    private static int clampByte(int v) {
 return Math.max(0, Math.min(255, v));
    }

    private static int clamp(int v, int n) {
        return Math.max(0, Math.min(n - 1, v));
    }

    private void resetAttrs() {
        fg = COLOR_DEFAULT;
        bg = COLOR_DEFAULT;
 attr = 0;
    }

    private void eraseDisplay(int mode) {
 if (mode == 0) {
     screen[curR].clear(curC, cols, bg);
     for (int r = curR + 1; r < rows; r++) screen[r].clear(0, cols, bg);
        } else if (mode == 1) {
     for (int r = 0; r < curR; r++) screen[r].clear(0, cols, bg);
     screen[curR].clear(0, curC + 1, bg);
        } else {
     for (int r = 0; r < rows; r++) screen[r].clear(0, cols, bg);
     if (mode == 3) scrollback.clear();
        }
    }

    private void eraseLine(int mode) {
        Row row = screen[curR];
 if (mode == 0) row.clear(curC, cols, bg);
        else if (mode == 1) row.clear(0, curC + 1, bg);
        else row.clear(0, cols, bg);
    }

    private void insertLines(int n) {
        if (curR < top || curR > bottom) return;
 int savedTop = top;
 top = curR;
 scrollDown(Math.min(n, bottom - curR + 1));
        top = savedTop;
        curC = 0;
    }

    private void deleteLines(int n) {
        if (curR < top || curR > bottom) return;
 int savedTop = top;
 top = curR;
 // Lignes supprimées dans une région : pas d'historique.
        boolean savedAlt = altScreen;
 altScreen = true;
 scrollUp(Math.min(n, bottom - curR + 1));
        altScreen = savedAlt;
        top = savedTop;
        curC = 0;
    }

    private void insertChars(int n) {
        Row row = screen[curR];
        n = Math.min(n, cols - curC);
 int move = cols - curC - n;
        System.arraycopy(row.text, curC, row.text, curC + n, move);
        System.arraycopy(row.fg, curC, row.fg, curC + n, move);
        System.arraycopy(row.bg, curC, row.bg, curC + n, move);
        System.arraycopy(row.attr, curC, row.attr, curC + n, move);
        row.clear(curC, curC + n, bg);
    }

    private void deleteChars(int n) {
        Row row = screen[curR];
 n = Math.min(n, cols - curC);
        int move = cols - curC - n;
        System.arraycopy(row.text, curC + n, row.text, curC, move);
        System.arraycopy(row.fg, curC + n, row.fg, curC, move);
 System.arraycopy(row.bg, curC + n, row.bg, curC, move);
        System.arraycopy(row.attr, curC + n, row.attr, curC, move);
 row.clear(cols - n, cols, bg);
    }

    private void saveCursor() {
        savedR = curR;
        savedC = curC;
    }

    private void restoreCursor() {
 curR = clamp(savedR, rows);
        curC = clamp(savedC, cols);
        wrapPending = false;
    }

    private void setAltScreen(boolean on) {
        if (on == altScreen) return;
 if (on) {
     saveCursor();
     mainScreen = screen;
     screen = newScreen(rows, cols);
     altScreen = true;
        } else {
     screen = mainScreen;
     mainScreen = null;
     altScreen = false;
     restoreCursor();
        }
        top = 0;
        bottom = rows - 1;
    }

    private void reset() {
        resetAttrs();
 if (altScreen) setAltScreen(false);
        screen = newScreen(rows, cols);
        curR = curC = 0;
 top = 0;
        bottom = rows - 1;
        cursorVisible = true;
 wrapPending = false;
    }

    private void respond(String s) {
 if (responder != null) responder.respond(s.getBytes(StandardCharsets.UTF_8));
    }

    private static Row[] newScreen(int rows, int cols) {
 Row[] s = new Row[rows];
        for (int i = 0; i < rows; i++) s[i] = new Row(cols, COLOR_DEFAULT);
        return s;
    }

    // ───────────────────────────── Taille ─────────────────────────────

    /** Redimensionne en gardant le curseur visible : les lignes qui sortent par le haut vont dans l'historique. */
    public synchronized void resize(int newRows, int newCols) {
        newRows = Math.max(1, newRows);
        newCols = Math.max(1, newCols);
        if (newRows == rows && newCols == cols) return;
        int shift = Math.max(0, curR - (newRows - 1));
        for (int i = 0; i < shift; i++) {
     if (!altScreen && maxScrollback > 0) scrollback.add(screen[i]);
        }
        while (scrollback.size() > maxScrollback) scrollback.remove(0);
        screen = reshape(screen, shift, newRows, newCols);
        if (mainScreen != null) mainScreen = reshape(mainScreen, 0, newRows, newCols);
 curR -= shift;
        rows = newRows;
 cols = newCols;
        top = 0;
 bottom = rows - 1;
 curR = clamp(curR, rows);
 curC = clamp(curC, cols);
 savedR = clamp(savedR, rows);
        savedC = clamp(savedC, cols);
        wrapPending = false;
        revision++;
    }

    private static Row[] reshape(Row[] old, int from, int newRows, int newCols) {
        Row[] s = new Row[newRows];
 for (int i = 0; i < newRows; i++) {
     int src = from + i;
     s[i] = src < old.length ? old[src].resized(newCols) : new Row(newCols, COLOR_DEFAULT);
        }
 return s;
    }

    // ───────────────────────────── Lecture (rendu, tests) ─────────────────────────────

    public synchronized int getRows() { return rows; }
    public synchronized int getCols() { return cols; }
    public synchronized int getCursorRow() { return curR; }
    public synchronized int getCursorCol() { return curC; }
    public synchronized boolean isCursorVisible() { return cursorVisible; }
    public synchronized boolean isAltScreen() { return altScreen; }
    public synchronized int getScrollbackSize() { return scrollback.size(); }
    public synchronized long getRevision() { return revision; }

    /** index ≥ 0 : ligne d'écran ; index < 0 : historique (-1 = dernière ligne sortie). */
    public synchronized Row getRow(int index) {
        if (index >= 0) return screen[Math.min(index, rows - 1)];
        int i = scrollback.size() + index;
        return i >= 0 ? scrollback.get(i) : null;
    }

    public synchronized String getLineText(int index) {
        Row r = getRow(index);
        return r == null ? "" : r.trimmed();
    }
}
