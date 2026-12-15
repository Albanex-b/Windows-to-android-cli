/* SPDX-License-Identifier: MIT OR Apache-2.0 */
package io.w2a.runtime;

import android.content.Context;
import android.content.res.AssetManager;
import java.io.BufferedReader;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;

/**
 * Méthode runtime Python : extrait la bibliothèque standard et le code de
 * l'application depuis les assets vers {@code files/w2a-py}.
 *
 * <p>L'extraction n'a lieu qu'au premier lancement d'une version donnée de l'APK
 * (marqueur = date de mise à jour du paquet + ABI). La liste des fichiers vient
 * de {@code assets/w2a-files.txt}, générée par w2a au build : pas de parcours
 * récursif lent de l'AssetManager.
 *
 * <p>Organisation des assets :
 * <ul>
 *   <li>{@code python/lib/pythonX.Y/…} : bibliothèque standard commune ;</li>
 *   <li>{@code pyabi/<abi>/…} : modules natifs (lib-dynload) et sysconfig de l'ABI,
 *       recopiés dans {@code python/lib/pythonX.Y/} ;</li>
 *   <li>{@code app/…} : sources du projet et {@code __w2a_main__.py}.</li>
 * </ul>
 */
final class PythonAssets {
    private PythonAssets() {}

    /** Racine extraite : contient {@code python/} (PYTHONHOME) et {@code app/}. */
    static File prepare(Context ctx) throws IOException {
        File root = new File(ctx.getFilesDir(), "w2a-py");
        String abi = abi(ctx.getApplicationInfo().nativeLibraryDir);
        long stamp;
        try {
     stamp = ctx.getPackageManager().getPackageInfo(ctx.getPackageName(), 0).lastUpdateTime;
        } catch (Exception e) {
     stamp = -1;
        }
 String want = stamp + "/" + abi;
        File marker = new File(root, ".w2a-stamp");
        if (stamp != -1 && want.equals(readSmall(marker))) return root;

 deleteTree(root);
        if (!root.mkdirs() && !root.isDirectory()) throw new IOException("mkdir " + root);

        AssetManager am = ctx.getAssets();
        List<String> files = new ArrayList<>();
        try (BufferedReader r = new BufferedReader(
         new InputStreamReader(am.open("w2a-files.txt"), StandardCharsets.UTF_8))) {
     String line;
     while ((line = r.readLine()) != null) {
         if (!line.isEmpty()) files.add(line);
     }
        }
        String libPy = "python/lib/python" + W2aConfig.PY_VERSION + "/";
 String abiPrefix = "pyabi/" + abi + "/";
        byte[] buf = new byte[65536];
        for (String asset : files) {
     String dest;
     if (asset.startsWith("pyabi/")) {
         if (!asset.startsWith(abiPrefix)) continue;
  dest = libPy + asset.substring(abiPrefix.length());
     } else {
  dest = asset;
     }
     if (dest.contains("..")) continue; // index généré par w2a : simple garde-fou
     File out = new File(root, dest);
     File parent = out.getParentFile();
     if (parent != null && !parent.isDirectory() && !parent.mkdirs()) {
  throw new IOException("mkdir " + parent);
     }
     try (InputStream in = am.open(asset);
   OutputStream os = new FileOutputStream(out)) {
         int n;
         while ((n = in.read(buf)) > 0) os.write(buf, 0, n);
     }
        }
        try (OutputStream os = new FileOutputStream(marker)) {
     os.write(want.getBytes(StandardCharsets.UTF_8));
        }
        return root;
    }

    /** ABI réellement installée, déduite de nativeLibraryDir (…/lib/arm64, …/lib/x86_64). */
    static String abi(String nativeLibraryDir) {
 String name = new File(nativeLibraryDir).getName();
        switch (name) {
            case "arm64": return "arm64-v8a";
     case "arm": return "armeabi-v7a";
     default: return name; // x86_64, x86
 }
    }

    private static String readSmall(File f) {
        if (!f.isFile()) return null;
 try (InputStream in = new java.io.FileInputStream(f)) {
     byte[] b = new byte[256];
     int n = in.read(b);
     return n <= 0 ? "" : new String(b, 0, n, StandardCharsets.UTF_8);
        } catch (IOException e) {
            return null;
 }
    }

    private static void deleteTree(File f) {
        File[] children = f.listFiles();
        if (children != null) {
     for (File c : children) deleteTree(c);
        }
 //noinspection ResultOfMethodCallIgnored
        f.delete();
    }
}
