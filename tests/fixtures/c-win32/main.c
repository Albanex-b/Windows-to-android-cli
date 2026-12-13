/* Petit outil Windows : message coloré, journal sur disque, chronométrage.
   Fixture volontairement non portable pour tester l'inspection. */
#include <stdio.h>
#include <windows.h>
#include <conio.h>

int main(int argc, char **argv) {
    HANDLE out = GetStdHandle(STD_OUTPUT_HANDLE);
    DWORD start = GetTickCount();

    SetConsoleTextAttribute(out, FOREGROUND_GREEN | FOREGROUND_INTENSITY);
    printf("Hello from Windows!\n");
    SetConsoleTextAttribute(out, FOREGROUND_RED | FOREGROUND_GREEN | FOREGROUND_BLUE);

    FILE *log = fopen("C:\\Users\\Public\\w2a-demo.log", "a");
    if (log) {
 fprintf(log, "run\n");
 fclose(log);
    }

    Sleep(100);
    printf("elapsed: %lu ms\n", (unsigned long)(GetTickCount() - start));

    if (argc > 1 && argv[1][0] == 'w') {
        printf("press a key...\n");
 _getch();
    }
    system("cls");
    return 0;
}
