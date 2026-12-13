/*
 * w2a_pty.c — pseudo-terminal pour le runtime Android de w2a.
 *
 * Lance le programme converti dans un vrai PTY (posix_openpt) pour que les
 * programmes interactifs (curses, crossterm, saisie ligne à ligne) se comportent
 * comme dans une console : isatty() vrai, mode canonique, écho, taille de fenêtre.
 *
 * Aucun root requis : posix_openpt/fork/execve sont permis dans le bac à sable
 * d'une application, et le binaire est exécuté depuis nativeLibraryDir (seul
 * emplacement exécutable autorisé depuis Android 10, règle W^X).
 *
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
#include <errno.h>
#include <fcntl.h>
#include <jni.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/wait.h>
#include <termios.h>
#include <unistd.h>

static void throw_io(JNIEnv *env, const char *what, int err) {
    char msg[256];
    snprintf(msg, sizeof msg, "%s: %s", what, strerror(err));
    jclass cls = (*env)->FindClass(env, "java/io/IOException");
    if (cls != NULL) (*env)->ThrowNew(env, cls, msg);
}

/* Copie un String[] Java en tableau C terminé par NULL (alloué avant fork()). */
static char **to_c_array(JNIEnv *env, jobjectArray arr) {
    jsize n = arr == NULL ? 0 : (*env)->GetArrayLength(env, arr);
    char **out = calloc((size_t)n + 1, sizeof(char *));
    if (out == NULL) return NULL;
    for (jsize i = 0; i < n; i++) {
        jstring s = (jstring)(*env)->GetObjectArrayElement(env, arr, i);
 const char *utf = (*env)->GetStringUTFChars(env, s, NULL);
        out[i] = strdup(utf != NULL ? utf : "");
 if (utf != NULL) (*env)->ReleaseStringUTFChars(env, s, utf);
 (*env)->DeleteLocalRef(env, s);
    }
    return out;
}

static void free_c_array(char **a) {
    if (a == NULL) return;
    for (char **p = a; *p != NULL; p++) free(*p);
    free(a);
}

JNIEXPORT jintArray JNICALL
Java_io_w2a_runtime_Pty_spawn(JNIEnv *env, jclass clazz, jstring jpath, jobjectArray jargv,
  jobjectArray jenvp, jstring jcwd, jint rows, jint cols) {
    (void)clazz;
    int master = posix_openpt(O_RDWR | O_NOCTTY | O_CLOEXEC);
    if (master < 0) {
        throw_io(env, "posix_openpt", errno);
        return NULL;
    }
    char slave_name[64];
    if (grantpt(master) != 0 || unlockpt(master) != 0 ||
        ptsname_r(master, slave_name, sizeof slave_name) != 0) {
 int err = errno;
        close(master);
        throw_io(env, "pty setup", err);
        return NULL;
    }

    /* UTF-8 en entrée, pas de contrôle de flux XON/XOFF (Ctrl+S ne doit pas figer l'écran). */
    struct termios tios;
    if (tcgetattr(master, &tios) == 0) {
        tios.c_iflag |= IUTF8;
 tios.c_iflag &= ~(IXON | IXOFF);
 tcsetattr(master, TCSANOW, &tios);
    }
    struct winsize ws = {.ws_row = (unsigned short)rows, .ws_col = (unsigned short)cols};
    ioctl(master, TIOCSWINSZ, &ws);

    const char *path = (*env)->GetStringUTFChars(env, jpath, NULL);
    const char *cwd = jcwd != NULL ? (*env)->GetStringUTFChars(env, jcwd, NULL) : NULL;
    char **argv = to_c_array(env, jargv);
    char **envp = to_c_array(env, jenvp);

    pid_t pid = (argv != NULL && envp != NULL && path != NULL) ? fork() : -1;
    if (pid == 0) {
        /* Enfant : uniquement des appels sûrs après fork(). */
        setsid();
        int slave = open(slave_name, O_RDWR);
 if (slave < 0) _exit(126);
        ioctl(slave, TIOCSCTTY, 0);
        dup2(slave, 0);
 dup2(slave, 1);
        dup2(slave, 2);
        if (slave > 2) close(slave);
        sigset_t none;
 sigemptyset(&none);
        sigprocmask(SIG_SETMASK, &none, NULL);
 for (int s = 1; s < 32; s++) signal(s, SIG_DFL);
        if (cwd != NULL) chdir(cwd);
        execve(path, argv, envp);
        dprintf(2, "w2a: exec %s: %s\r\n", path, strerror(errno));
 _exit(127);
    }
    int fork_err = errno;

    if (path != NULL) (*env)->ReleaseStringUTFChars(env, jpath, path);
    if (cwd != NULL) (*env)->ReleaseStringUTFChars(env, jcwd, cwd);
    free_c_array(argv);
    free_c_array(envp);

    if (pid < 0) {
        close(master);
 throw_io(env, "fork", fork_err);
        return NULL;
    }
    jintArray result = (*env)->NewIntArray(env, 2);
    if (result == NULL) return NULL;
    jint values[2] = {master, (jint)pid};
    (*env)->SetIntArrayRegion(env, result, 0, 2, values);
    return result;
}

JNIEXPORT void JNICALL
Java_io_w2a_runtime_Pty_resize(JNIEnv *env, jclass clazz, jint fd, jint rows, jint cols) {
    (void)env;
    (void)clazz;
    struct winsize ws = {.ws_row = (unsigned short)rows, .ws_col = (unsigned short)cols};
    ioctl(fd, TIOCSWINSZ, &ws);
}

/* Code de sortie, ou -signal si le processus a été tué. */
JNIEXPORT jint JNICALL
Java_io_w2a_runtime_Pty_waitFor(JNIEnv *env, jclass clazz, jint pid) {
    (void)env;
    (void)clazz;
    int status = 0;
    while (waitpid(pid, &status, 0) < 0) {
 if (errno != EINTR) return -1;
    }
    if (WIFEXITED(status)) return WEXITSTATUS(status);
    if (WIFSIGNALED(status)) return -WTERMSIG(status);
    return -1;
}

JNIEXPORT void JNICALL
Java_io_w2a_runtime_Pty_hangup(JNIEnv *env, jclass clazz, jint pid) {
    (void)env;
    (void)clazz;
    if (pid > 0) kill(-pid, SIGHUP); /* tout le groupe de processus (setsid) */
}
