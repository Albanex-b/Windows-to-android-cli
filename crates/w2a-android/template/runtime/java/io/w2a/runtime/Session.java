/* SPDX-License-Identifier: MIT OR Apache-2.0 */
package io.w2a.runtime;

import android.os.ParcelFileDescriptor;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.util.List;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** Un processus lancé dans un PTY, avec un fil de lecture et un fil d'écriture. */
final class Session {
    interface Callback {
        /** Appelé sur le fil de lecture. */
        void onOutput(byte[] buffer, int length);

 /** Appelé une fois, sur le fil de lecture, quand le processus est terminé. */
        void onExit(int code);
    }

    private final int pid;
    private final int fd;
    private final ParcelFileDescriptor pfd;
    private final FileOutputStream out;
    // Écritures hors du fil UI : un tampon PTY plein bloquerait l'interface.
    private final ExecutorService writer = Executors.newSingleThreadExecutor();
    private volatile boolean alive = true;

    private Session(int fd, int pid) {
        this.fd = fd;
 this.pid = pid;
        this.pfd = ParcelFileDescriptor.adoptFd(fd);
        this.out = new FileOutputStream(pfd.getFileDescriptor());
    }

    static Session start(String exe, String[] argv, List<String> env, String cwd, int rows, int cols,
    final Callback cb) throws IOException {
        int[] r = Pty.spawn(exe, argv, env.toArray(new String[0]), cwd, rows, cols);
        final Session s = new Session(r[0], r[1]);
 Thread reader = new Thread(() -> s.readLoop(cb), "w2a-pty-reader");
        reader.setDaemon(true);
 reader.start();
        return s;
    }

    private void readLoop(Callback cb) {
        byte[] buf = new byte[8192];
 try (FileInputStream in = new FileInputStream(pfd.getFileDescriptor())) {
     int n;
     while ((n = in.read(buf)) > 0) cb.onOutput(buf, n);
 } catch (IOException ignored) {
     // EIO : l'esclave est fermé, le processus est terminé. Comportement normal sous Linux.
        }
        int code = Pty.waitFor(pid);
        alive = false;
        writer.shutdownNow();
 try {
            pfd.close();
 } catch (IOException ignored) {
        }
        cb.onExit(code);
    }

    void write(final byte[] data) {
        if (!alive) return;
        writer.execute(() -> {
     try {
  out.write(data);
     } catch (IOException ignored) {
     }
        });
    }

    void resize(int rows, int cols) {
        if (alive) Pty.resize(fd, rows, cols);
    }

    boolean isAlive() {
 return alive;
    }

    void hangup() {
        if (alive) Pty.hangup(pid);
    }
}
