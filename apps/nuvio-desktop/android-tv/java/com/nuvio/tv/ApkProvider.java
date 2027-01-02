package com.nuvio.tv;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.database.Cursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;

import java.io.File;
import java.io.FileNotFoundException;

/**
 * Lille indbygget indholdsudbyder, så installationsvinduet kan læse den
 * hentede opdaterings-APK uden FileProvider fra AndroidX.
 */
public class ApkProvider extends ContentProvider {
    private static volatile String apkPath;

    public static void setApkPath(String path) {
        apkPath = path;
    }

    @Override
    public boolean onCreate() {
        return true;
    }

    @Override
    public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        String path = apkPath;
        if (path == null || path.isEmpty()) {
            throw new FileNotFoundException("Ingen opdaterings-APK.");
        }
        File file = new File(path);
        if (!file.isFile()) {
            throw new FileNotFoundException("Opdaterings-APK'en findes ikke.");
        }
        return ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override
    public String getType(Uri uri) {
        return "application/vnd.android.package-archive";
    }

    @Override
    public Cursor query(Uri uri, String[] projection, String selection,
                        String[] selectionArgs, String sortOrder) {
        return null;
    }

    @Override
    public Uri insert(Uri uri, ContentValues values) {
        return null;
    }

    @Override
    public int delete(Uri uri, String selection, String[] selectionArgs) {
        return 0;
    }

    @Override
    public int update(Uri uri, ContentValues values, String selection, String[] selectionArgs) {
        return 0;
    }
}
