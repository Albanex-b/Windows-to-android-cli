/* SPDX-License-Identifier: MIT OR Apache-2.0 */
/*
 * Lanceur de la méthode runtime Python : l'interpréteur `python` standard, lié à
 * libpython3.x.so (CPython officiel pour Android, embarqué dans lib/<abi>/).
 *
 * Il est exécuté comme un programme natif ordinaire (libw2a_main.so dans
 * nativeLibraryDir) : PYTHONHOME pointe vers la bibliothèque standard extraite
 * des assets, LD_LIBRARY_PATH vers nativeLibraryDir (fixés par MainActivity).
 *
 * `sys.executable` est fixé explicitement au chemin réel du binaire : argv[0] est le
 * nom de l'application, pas un chemin. Sans cela, CPython se croit « intégré dans
 * une application » et redirige stdout/stderr vers logcat au lieu du terminal.
 */
#include <Python.h>
#include <limits.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    PyStatus status;
    PyConfig config;
    PyConfig_InitPythonConfig(&config);

    status = PyConfig_SetBytesArgv(&config, argc, argv);
    if (PyStatus_Exception(status)) goto fail;

    char exe[PATH_MAX];
    if (realpath("/proc/self/exe", exe) != NULL) {
 status = PyConfig_SetBytesString(&config, &config.executable, exe);
 if (PyStatus_Exception(status)) goto fail;
    }

    status = Py_InitializeFromConfig(&config);
    if (PyStatus_Exception(status)) goto fail;
    PyConfig_Clear(&config);
    return Py_RunMain();

fail:
    PyConfig_Clear(&config);
    if (PyStatus_IsExit(status)) return status.exitcode;
    Py_ExitStatusException(status);
}
