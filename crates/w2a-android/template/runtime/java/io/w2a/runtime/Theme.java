/* SPDX-License-Identifier: MIT OR Apache-2.0 */
package io.w2a.runtime;

/**
 * Thème « établi » : un banc de mesure sombre, encre phosphore, accent ambre.
 * Mêmes valeurs que la console web (crates/w2a-web/assets/app.css).
 */
final class Theme {
    private Theme() {}

    static final int BG = 0xFF0E1110; // charbon
    static final int PANEL = 0xFF151A18;     // paillasse
    static final int RULE = 0xFF26302B;      // filet
    static final int FG = 0xFFD8DED9;        // encre
    static final int MUTED = 0xFF8A978F;     // graphite
    static final int ACCENT = 0xFFF0A83A;    // ambre (actions, curseur)
    static final int OK = 0xFF3DDC84; // vert Android (succès)
    static final int ERROR = 0xFFFF6B5B;     // corail (échec)
}
