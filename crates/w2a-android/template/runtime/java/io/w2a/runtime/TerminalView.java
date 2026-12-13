/* SPDX-License-Identifier: MIT OR Apache-2.0 */
package io.w2a.runtime;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Typeface;
import android.text.InputType;
import android.util.TypedValue;
import android.view.GestureDetector;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.View;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;
import java.nio.charset.StandardCharsets;

/** Affiche un TerminalEmulator et convertit clavier/écran tactile en octets pour le PTY. */
final class TerminalView extends View {
    interface Output {
 void write(byte[] data);

 void resize(int rows, int cols);
    }

    private final TerminalEmulator emu;
    private final Paint text = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint fill = new Paint();
    private final GestureDetector gestures;
    private Output output;
    private float cellW, cellH, baseline;
    private int scrollOffset; // lignes d'historique remontées (0 = bas de l'écran)
    private float scrollRemainder;
    private boolean ctrl;
    private Runnable onCtrlChanged;

    TerminalView(Context ctx, TerminalEmulator emu) {
        super(ctx);
        this.emu = emu;
        setFocusable(true);
 setFocusableInTouchMode(true);
        text.setTypeface(Typeface.MONOSPACE);
        setTextSizeSp(13f);
        gestures = new GestureDetector(ctx, new GestureDetector.SimpleOnGestureListener() {
     @Override
     public boolean onSingleTapUp(MotionEvent e) {
         showKeyboard();
         return true;
     }

     @Override
            public boolean onScroll(MotionEvent e1, MotionEvent e2, float dx, float dy) {
         scrollRemainder -= dy / cellH;
  int lines = (int) scrollRemainder;
         if (lines != 0) {
      scrollRemainder -= lines;
      scrollOffset = Math.max(0, Math.min(emu.getScrollbackSize(), scrollOffset + lines));
      invalidate();
         }
  return true;
     }
        });
    }

    void setOutput(Output o) {
        this.output = o;
    }

    void setOnCtrlChanged(Runnable r) {
 this.onCtrlChanged = r;
    }

    void setTextSizeSp(float sp) {
        text.setTextSize(TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, sp, getResources().getDisplayMetrics()));
        cellW = text.measureText("M");
        Paint.FontMetrics fm = text.getFontMetrics();
        cellH = (float) Math.ceil(fm.descent - fm.ascent);
 baseline = -fm.ascent;
    }

    /** Appelé après chaque bloc de sortie : on revient en bas et on redessine. */
    void onScreenUpdated() {
        scrollOffset = 0;
 invalidate();
    }

    boolean isCtrlActive() {
 return ctrl;
    }

    void toggleCtrl() {
 ctrl = !ctrl;
        if (onCtrlChanged != null) onCtrlChanged.run();
    }

    void showKeyboard() {
        requestFocus();
 InputMethodManager imm = (InputMethodManager) getContext().getSystemService(Context.INPUT_METHOD_SERVICE);
        if (imm != null) imm.showSoftInput(this, InputMethodManager.SHOW_IMPLICIT);
    }

    // ───────────────────────────── Taille et rendu ─────────────────────────────

    @Override
    protected void onSizeChanged(int w, int h, int oldw, int oldh) {
        int cols = Math.max(4, (int) (w / cellW));
 int rows = Math.max(2, (int) (h / cellH));
        emu.resize(rows, cols);
 if (output != null) output.resize(rows, cols);
    }

    @Override
    protected void onDraw(Canvas c) {
 c.drawColor(Theme.BG);
        synchronized (emu) {
     int rows = emu.getRows();
     int cols = emu.getCols();
     for (int r = 0; r < rows; r++) {
         TerminalEmulator.Row row = emu.getRow(r - scrollOffset);
         if (row != null) drawRow(c, row, r, cols);
     }
     if (scrollOffset == 0 && emu.isCursorVisible()) {
  float x = emu.getCursorCol() * cellW;
  float y = emu.getCursorRow() * cellH;
         fill.setColor(Theme.ACCENT);
         fill.setAlpha(isFocused() ? 200 : 90);
         c.drawRect(x, y, x + cellW, y + cellH, fill);
            }
        }
 if (scrollOffset > 0) {
     // Repère discret : on lit l'historique, la sortie continue en bas.
            text.setColor(Theme.ACCENT);
            String tag = "↑ " + scrollOffset;
            c.drawText(tag, getWidth() - text.measureText(tag) - cellW, baseline, text);
 }
    }

    private void drawRow(Canvas c, TerminalEmulator.Row row, int r, int cols) {
        int n = Math.min(cols, row.text.length);
        float y = r * cellH;
 // 1. Fonds (y compris vidéo inverse).
        for (int i = 0; i < n; i++) {
     int bg = background(row, i);
     if (bg != Theme.BG) {
         fill.setColor(bg);
         c.drawRect(i * cellW, y, (i + 1) * cellW, y + cellH, fill);
     }
        }
        // 2. Texte, par séries de même style pour limiter les appels de dessin.
 int start = 0;
        while (start < n) {
     int fg = foreground(row, start);
     byte attr = row.attr[start];
     int end = start + 1;
     while (end < n && foreground(row, end) == fg && row.attr[end] == attr) end++;
     text.setColor(fg);
     text.setFakeBoldText((attr & TerminalEmulator.ATTR_BOLD) != 0);
     text.setUnderlineText((attr & TerminalEmulator.ATTR_UNDERLINE) != 0);
     if ((attr & TerminalEmulator.ATTR_DIM) != 0) text.setAlpha(150);
     c.drawText(row.text, start, end - start, start * cellW, y + baseline, text);
     start = end;
 }
        text.setFakeBoldText(false);
 text.setUnderlineText(false);
    }

    private static int resolve(int color, int def) {
        return color == TerminalEmulator.COLOR_DEFAULT ? def : color;
    }

    private static int foreground(TerminalEmulator.Row row, int i) {
 boolean inv = (row.attr[i] & TerminalEmulator.ATTR_INVERSE) != 0;
        return inv ? resolve(row.bg[i], Theme.BG) : resolve(row.fg[i], Theme.FG);
    }

    private static int background(TerminalEmulator.Row row, int i) {
 boolean inv = (row.attr[i] & TerminalEmulator.ATTR_INVERSE) != 0;
        return inv ? resolve(row.fg[i], Theme.FG) : resolve(row.bg[i], Theme.BG);
    }

    // ───────────────────────────── Entrées ─────────────────────────────

    @Override
    public boolean onTouchEvent(MotionEvent e) {
        return gestures.onTouchEvent(e) || super.onTouchEvent(e);
    }

    @Override
    public boolean onCheckIsTextEditor() {
        return true;
    }

    @Override
    public InputConnection onCreateInputConnection(EditorInfo info) {
        // Pas de suggestions ni de correction : un terminal reçoit les touches telles quelles.
 info.inputType = InputType.TYPE_CLASS_TEXT
         | InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD
  | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS;
        info.imeOptions = EditorInfo.IME_FLAG_NO_FULLSCREEN | EditorInfo.IME_FLAG_NO_EXTRACT_UI;
        return new BaseInputConnection(this, true) {
            @Override
     public boolean commitText(CharSequence t, int newCursorPosition) {
  sendText(t);
         getEditable().clear();
  return true;
            }

     @Override
     public boolean deleteSurroundingText(int before, int after) {
         for (int i = 0; i < Math.max(1, before); i++) send(new byte[] {0x7f});
         return true;
     }
        };
    }

    @Override
    public boolean onKeyDown(int keyCode, KeyEvent e) {
 String seq = keySequence(keyCode);
        if (seq != null) {
            sendSequence(seq);
     return true;
        }
 int ch = e.getUnicodeChar(e.getMetaState() & ~KeyEvent.META_CTRL_MASK);
        if (ch != 0) {
     if (e.isCtrlPressed()) ctrl = true;
     sendText(String.valueOf((char) ch));
            return true;
 }
        return super.onKeyDown(keyCode, e);
    }

    private static String keySequence(int keyCode) {
 switch (keyCode) {
     case KeyEvent.KEYCODE_ENTER:
     case KeyEvent.KEYCODE_NUMPAD_ENTER: return "\r";
            case KeyEvent.KEYCODE_DEL: return "\u007f";
     case KeyEvent.KEYCODE_FORWARD_DEL: return "\033[3~";
     case KeyEvent.KEYCODE_TAB: return "\t";
     case KeyEvent.KEYCODE_ESCAPE: return "\033";
     case KeyEvent.KEYCODE_DPAD_UP: return "\033[A";
     case KeyEvent.KEYCODE_DPAD_DOWN: return "\033[B";
     case KeyEvent.KEYCODE_DPAD_RIGHT: return "\033[C";
     case KeyEvent.KEYCODE_DPAD_LEFT: return "\033[D";
     case KeyEvent.KEYCODE_MOVE_HOME: return "\033[H";
     case KeyEvent.KEYCODE_MOVE_END: return "\033[F";
     case KeyEvent.KEYCODE_PAGE_UP: return "\033[5~";
     case KeyEvent.KEYCODE_PAGE_DOWN: return "\033[6~";
     default: return null;
        }
    }

    /** Texte saisi : Entrée → CR, Ctrl collant appliqué à la première lettre. */
    void sendText(CharSequence t) {
        StringBuilder sb = new StringBuilder(t.length());
 for (int i = 0; i < t.length(); i++) {
     char c = t.charAt(i);
     if (c == '\n') c = '\r';
     if (ctrl) {
  ctrl = false;
         if (onCtrlChanged != null) onCtrlChanged.run();
  char u = Character.toUpperCase(c);
         if (u >= '@' && u <= '_') c = (char) (u - '@');
     }
     sb.append(c);
        }
 send(sb.toString().getBytes(StandardCharsets.UTF_8));
    }

    void sendSequence(String s) {
        send(s.getBytes(StandardCharsets.UTF_8));
    }

    private void send(byte[] b) {
 if (output != null) output.write(b);
        if (scrollOffset != 0) {
     scrollOffset = 0;
     invalidate();
        }
    }
}
