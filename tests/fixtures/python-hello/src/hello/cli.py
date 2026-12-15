"""Fixture w2a : preuve que l'interpréteur, la stdlib et les modules natifs marchent."""
import hashlib
import json
import platform
import sqlite3
import ssl
import sys


def main():
    print("Bonjour depuis Python", platform.python_version(), "sur", sys.platform)
    print("json:", json.dumps({"ok": True}))
    print("sha256:", hashlib.sha256(b"w2a").hexdigest()[:12])
    print("sqlite:", sqlite3.connect(":memory:").execute("select 6*7").fetchone()[0])
    print("ssl:", ssl.OPENSSL_VERSION.split()[0])
    print("W2A_PY_OK")
    return 0
