"""Mini-gestionnaire de notes en console (fixture Windows)."""
import os
import sys
import msvcrt
from colorama import Fore, Style, init

NOTES = os.path.join(os.environ.get("APPDATA", "."), "notes.txt")


def clear():
    os.system("cls")


def add_note(text):
    with open(NOTES, "a", encoding="utf-8") as f:
        f.write(text + "\n")


def list_notes():
    if not os.path.exists(NOTES):
        print(Fore.YELLOW + "Aucune note." + Style.RESET_ALL)
        return
    with open(NOTES, encoding="utf-8") as f:
        for i, line in enumerate(f, 1):
     print(f"{Fore.CYAN}{i:>3}{Style.RESET_ALL} {line.rstrip()}")


def main():
    init()
    if len(sys.argv) > 2 and sys.argv[1] == "add":
        add_note(" ".join(sys.argv[2:]))
        return 0
    list_notes()
    print("Appuyez sur une touche...")
    msvcrt.getch()
    return 0


if __name__ == "__main__":
    sys.exit(main())
