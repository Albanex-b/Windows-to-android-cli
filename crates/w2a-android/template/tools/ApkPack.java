/*
 * ApkPack — outil hôte lancé par `w2a build` avec `java ApkPack.java …` (JDK 11+).
 *
 * Ajoute classes.dex et lib/<abi>/*.so à l'APK de base produite par aapt2, sans
 * Gradle. Choix :
 *  - les entrées de l'APK de base gardent leur méthode (resources.arsc doit rester
 *    STORED pour targetSdk ≥ 30) ;
 *  - les .so sont STORED pour que zipalign -p puisse les aligner sur 16 Kio ;
 *  - toutes les dates sont fixes : deux builds identiques donnent le même octet près
 *    (avant signature).
 *
 * Usage : java ApkPack.java <base.apk> <sortie.apk> <classes.dex> <dossier-lib> [dossier-assets]
 *  - assets (méthode runtime Python) : noms toujours avec « / », même sous Windows
 *    (aapt2 -A y écrit des « \ », introuvables pour l'AssetManager).
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Enumeration;
import java.util.List;
import java.util.stream.Stream;
import java.util.zip.CRC32;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;
import java.util.zip.ZipOutputStream;

public class ApkPack {
    private static final long FIXED_TIME = 315_532_800_000L + 86_400_000L; // 1980-01-02 UTC

    public static void main(String[] args) throws IOException {
        if (args.length != 4 && args.length != 5) {
     System.err.println("usage: ApkPack <base.apk> <out.apk> <classes.dex> <lib-dir> [assets-dir]");
     System.exit(2);
        }
 Path base = Paths.get(args[0]);
 Path out = Paths.get(args[1]);
        Path dex = Paths.get(args[2]);
        Path libDir = Paths.get(args[3]);

        try (ZipFile zf = new ZipFile(base.toFile());
      OutputStream fos = Files.newOutputStream(out);
      ZipOutputStream zos = new ZipOutputStream(fos)) {
     Enumeration<? extends ZipEntry> en = zf.entries();
     while (en.hasMoreElements()) {
  ZipEntry e = en.nextElement();
  byte[] data;
  try (InputStream in = zf.getInputStream(e)) {
      data = readAll(in);
  }
         put(zos, e.getName(), data, e.getMethod() == ZipEntry.STORED);
     }
            put(zos, "classes.dex", Files.readAllBytes(dex), false);

     List<Path> libs = new ArrayList<>();
     if (Files.isDirectory(libDir)) {
         try (Stream<Path> s = Files.walk(libDir)) {
      s.filter(Files::isRegularFile).forEach(libs::add);
         }
            }
     Collections.sort(libs);
     for (Path p : libs) {
         String rel = libDir.relativize(p).toString().replace('\\', '/');
         put(zos, "lib/" + rel, Files.readAllBytes(p), true);
     }

     if (args.length == 5) {
         Path assets = Paths.get(args[4]);
  List<Path> files = new ArrayList<>();
  try (Stream<Path> s = Files.walk(assets)) {
      s.filter(Files::isRegularFile).forEach(files::add);
  }
         Collections.sort(files);
         for (Path p : files) {
      String rel = assets.relativize(p).toString().replace('\\', '/');
      put(zos, "assets/" + rel, Files.readAllBytes(p), false);
         }
     }
 }
    }

    private static void put(ZipOutputStream zos, String name, byte[] data, boolean stored) throws IOException {
 ZipEntry e = new ZipEntry(name);
 e.setTime(FIXED_TIME);
        if (stored) {
     CRC32 crc = new CRC32();
     crc.update(data);
     e.setMethod(ZipEntry.STORED);
     e.setSize(data.length);
            e.setCompressedSize(data.length);
     e.setCrc(crc.getValue());
        } else {
     e.setMethod(ZipEntry.DEFLATED);
        }
 zos.putNextEntry(e);
        zos.write(data);
 zos.closeEntry();
    }

    private static byte[] readAll(InputStream in) throws IOException {
        ByteArrayOutputStream bos = new ByteArrayOutputStream();
 byte[] buf = new byte[65536];
        int n;
        while ((n = in.read(buf)) > 0) bos.write(buf, 0, n);
        return bos.toByteArray();
    }
}
