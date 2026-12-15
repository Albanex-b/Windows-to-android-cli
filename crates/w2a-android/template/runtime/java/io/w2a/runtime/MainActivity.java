/* SPDX-License-Identifier: MIT OR Apache-2.0 */
package io.w2a.runtime;

import android.app.Activity;
import android.graphics.Typeface;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowManager;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.io.File;
import java.io.IOException;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.concurrent.atomic.AtomicBoolean;

/**
 * Écran unique de l'APK : une barre de titre, le terminal, et (rendus ansi/tui) une
 * rangée de touches qui manquent aux claviers tactiles.
 */
public final class MainActivity extends Activity {
    private final Handler ui = new Handler(Looper.getMainLooper());
    private final AtomicBoolean redrawPending = new AtomicBoolean();
    private TerminalEmulator emulator;
    private TerminalView terminal;
    private TextView status;
    private TextView restart;
    private TextView ctrlKey;
    private Session session;

    @Override
    protected void onCreate(Bundle state) {
 super.onCreate(state);
        getWindow().setStatusBarColor(Theme.PANEL);
 getWindow().setNavigationBarColor(Theme.BG);
        getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);

        boolean raw = "raw".equals(W2aConfig.RENDERING);
        emulator = new TerminalEmulator(24, 80, !raw, W2aConfig.SCROLLBACK);
 emulator.setResponder(data -> {
     Session s = session;
     if (s != null) s.write(data);
        });
        terminal = new TerminalView(this, emulator);
        terminal.setPadding(dp(6), dp(4), dp(6), dp(4));

 LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
 root.setBackgroundColor(Theme.BG);
        root.addView(header());
 root.addView(terminal, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));
        if (!raw) root.addView(extraKeys());
 setContentView(root);

        terminal.setOutput(new TerminalView.Output() {
     @Override
     public void write(byte[] data) {
         Session s = session;
  if (s != null) s.write(data);
     }

            @Override
     public void resize(int rows, int cols) {
         Session s = session;
         if (s != null) s.resize(rows, cols);
     }
        });
        // Démarrage après la première mise en page : la taille du terminal est alors connue.
 terminal.post(this::startSession);
    }

    @Override
    protected void onDestroy() {
        if (session != null) session.hangup();
        super.onDestroy();
    }

    private void startSession() {
        if (!W2aConfig.PYTHON) {
     launch(null);
     return;
 }
        // Méthode runtime Python : extraction de la stdlib (premier lancement seulement)
        // hors du fil UI, puis lancement de l'interpréteur.
        setStatus("● préparation de Python…", Theme.ACCENT, false);
        Thread t = new Thread(() -> {
     try {
  File root = PythonAssets.prepare(getApplicationContext());
         ui.post(() -> launch(root));
            } catch (IOException | RuntimeException e) {
         ui.post(() -> {
      emulator.feed("\033[31mw2a : extraction de Python impossible : " + e.getMessage() + "\033[0m\r\n");
      terminal.onScreenUpdated();
      setStatus("■ échec du lancement", Theme.ERROR, true);
         });
     }
        }, "w2a-python-extract");
 t.setDaemon(true);
 t.start();
    }

    /** @param pyRoot racine Python extraite, ou {@code null} pour un programme natif. */
    private void launch(File pyRoot) {
 String libDir = getApplicationInfo().nativeLibraryDir;
 String exe = libDir + "/libw2a_main.so";
        File home = new File(getFilesDir(), "home");
        File tmp = getCacheDir();
        //noinspection ResultOfMethodCallIgnored
        home.mkdirs();
        boolean raw = "raw".equals(W2aConfig.RENDERING);

        List<String> env = new ArrayList<>();
        env.add("HOME=" + home.getAbsolutePath());
 env.add("TMPDIR=" + tmp.getAbsolutePath());
 env.add("W2A_HOME=" + home.getAbsolutePath());
        env.add("W2A_APP_DIR=" + libDir);
        env.add("PATH=" + libDir + ":/system/bin:/system/xbin");
        env.add("LANG=C.UTF-8");
        env.add("TERM=" + (raw ? "dumb" : "xterm-256color"));
        if (!raw) env.add("COLORTERM=truecolor");
        for (String key : new String[] {"ANDROID_ROOT", "ANDROID_DATA", "ANDROID_ART_ROOT", "ANDROID_I18N_ROOT", "ANDROID_TZDATA_ROOT"}) {
     String v = System.getenv(key);
     if (v != null) env.add(key + "=" + v);
        }
        Collections.addAll(env, W2aConfig.EXTRA_ENV);

        List<String> args = new ArrayList<>();
        args.add(W2aConfig.PROGRAM_NAME);
        if (pyRoot != null) {
     env.add("PYTHONHOME=" + new File(pyRoot, "python").getAbsolutePath());
     env.add("LD_LIBRARY_PATH=" + libDir);
     env.add("PYTHONUNBUFFERED=1");
     env.add("PYTHONUTF8=1");
            // Pas de __pycache__ à côté de sources qu'on réextrait à chaque mise à jour.
            env.add("PYTHONDONTWRITEBYTECODE=1");
     args.add(new File(pyRoot, "app/__w2a_main__.py").getAbsolutePath());
        }
        Collections.addAll(args, W2aConfig.ARGS);
        String[] argv = args.toArray(new String[0]);

 try {
            session = Session.start(exe, argv, env, home.getAbsolutePath(),
      emulator.getRows(), emulator.getCols(), new Session.Callback() {
          @Override
          public void onOutput(byte[] buffer, int length) {
       emulator.feed(buffer, 0, length);
       // Regroupe les rafraîchissements : un seul invalidate en attente à la fois.
       if (redrawPending.compareAndSet(false, true)) {
           ui.post(() -> {
        redrawPending.set(false);
        terminal.onScreenUpdated();
    });
       }
          }

          @Override
          public void onExit(int code) {
       ui.post(() -> onProcessExit(code));
   }
      });
            setStatus("● en cours", Theme.ACCENT, false);
     terminal.requestFocus(); // clavier au premier toucher : pas d'ouverture forcée
        } catch (IOException | RuntimeException e) {
     emulator.feed("\033[31mw2a : impossible de lancer le programme : " + e.getMessage() + "\033[0m\r\n");
     terminal.onScreenUpdated();
     setStatus("■ échec du lancement", Theme.ERROR, true);
        }
    }

    private void onProcessExit(int code) {
        if (W2aConfig.TRANSCRIPT_LOG) logTranscript(code);
 String how = code >= 0 ? "code " + code : "signal " + (-code);
        emulator.feed("\r\n\033[2m── processus terminé · " + how + " ──\033[0m\r\n");
        terminal.onScreenUpdated();
        setStatus("■ terminé · " + how, code == 0 ? Theme.OK : Theme.ERROR, true);
    }

    /**
     * Builds debug uniquement : recopie l'écran final et le code de sortie dans logcat
     * (tag « w2a »). C'est la preuve d'exécution lue par `w2a verify` sur émulateur.
     * Désactivé en release : la sortie d'un programme peut contenir des données privées.
     */
    private void logTranscript(int code) {
        synchronized (emulator) {
     int first = -emulator.getScrollbackSize();
     int last = emulator.getRows() - 1;
     while (last >= 0 && emulator.getLineText(last).isEmpty()) last--;
     for (int i = first; i <= last; i++) Log.i("w2a", "W2A_LINE " + emulator.getLineText(i));
        }
 Log.i("w2a", "W2A_EXIT " + code);
    }

    private void setStatus(String text, int color, boolean canRestart) {
        status.setText(text);
 status.setTextColor(color);
        restart.setVisibility(canRestart ? View.VISIBLE : View.GONE);
    }

    // ───────────────────────────── Interface ─────────────────────────────

    private View header() {
        LinearLayout bar = new LinearLayout(this);
        bar.setOrientation(LinearLayout.HORIZONTAL);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setBackgroundColor(Theme.PANEL);
        bar.setPadding(dp(12), dp(8), dp(8), dp(8));

        TextView title = label(W2aConfig.TITLE, Theme.FG, 14);
        title.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        bar.addView(title, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        status = label("", Theme.MUTED, 12);
        bar.addView(status);

 restart = label("relancer", Theme.BG, 12);
        restart.setBackgroundColor(Theme.ACCENT);
 restart.setPadding(dp(10), dp(4), dp(10), dp(4));
        restart.setVisibility(View.GONE);
        restart.setOnClickListener(v -> {
     emulator.feed("\033[2J\033[H");
     startSession();
        });
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.leftMargin = dp(10);
 bar.addView(restart, lp);
 return bar;
    }

    private View extraKeys() {
 LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
 row.setBackgroundColor(Theme.PANEL);
        String[][] keys = {
     {"ESC", "\033"}, {"TAB", "\t"}, {"CTRL", null}, {"^C", "\003"},
            {"←", "\033[D"}, {"↓", "\033[B"}, {"↑", "\033[A"}, {"→", "\033[C"},
        };
        for (String[] k : keys) {
     TextView key = label(k[0], Theme.FG, 13);
            key.setGravity(Gravity.CENTER);
     key.setPadding(0, dp(10), 0, dp(10));
     final String seq = k[1];
     if (seq == null) {
  ctrlKey = key;
         key.setOnClickListener(v -> terminal.toggleCtrl());
     } else {
         key.setOnClickListener(v -> terminal.sendSequence(seq));
     }
            row.addView(key, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        }
 terminal.setOnCtrlChanged(() -> ctrlKey.setTextColor(terminal.isCtrlActive() ? Theme.ACCENT : Theme.FG));
        return row;
    }

    private TextView label(String s, int color, int sp) {
 TextView t = new TextView(this);
 t.setText(s);
        t.setTextColor(color);
 t.setTypeface(Typeface.MONOSPACE);
        t.setTextSize(TypedValue.COMPLEX_UNIT_SP, sp);
        return t;
    }

    private int dp(int v) {
        return Math.round(TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, v, getResources().getDisplayMetrics()));
    }
}
