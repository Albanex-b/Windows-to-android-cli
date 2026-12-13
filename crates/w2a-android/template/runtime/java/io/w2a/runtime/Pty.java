/* SPDX-License-Identifier: MIT OR Apache-2.0 */
package io.w2a.runtime;

/** Liaison JNI vers libw2a_pty.so (voir jni/w2a_pty.c). */
final class Pty {
    static {
        System.loadLibrary("w2a_pty");
    }

    private Pty() {}

    /** @return {descripteur maître du PTY, pid de l'enfant} */
    static native int[] spawn(String path, String[] argv, String[] envp, String cwd, int rows, int cols)
     throws java.io.IOException;

    static native void resize(int fd, int rows, int cols);

    /** Bloquant : code de sortie, ou -signal. */
    static native int waitFor(int pid);

    static native void hangup(int pid);
}
