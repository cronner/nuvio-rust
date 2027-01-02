package com.nuvio.tv;

import android.content.Context;
import android.content.Intent;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;
import android.widget.Toast;

/**
 * Åbner Androids installationsvindue for en APK, der ligger i appens cache.
 *
 * Returnerer 0 når installationsvinduet blev åbnet, 1 når brugeren først skal
 * tillade installation fra Nuvio TV (API 26+), og 2 ved fejl.
 */
public class ApkInstaller {
    public static final int OK = 0;
    public static final int NEED_PERMISSION = 1;
    public static final int FAILED = 2;

    public static int install(Context ctx, String path) {
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O
                    && !ctx.getPackageManager().canRequestPackageInstalls()) {
                try {
                    Intent settings = new Intent(
                            Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                            Uri.parse("package:" + ctx.getPackageName()));
                    settings.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                    ctx.startActivity(settings);
                    final Context app = ctx.getApplicationContext();
                    // Toast skal vises på UI-tråden (API 30+ kaster ellers).
                    new android.os.Handler(android.os.Looper.getMainLooper()).post(() ->
                            Toast.makeText(
                                    app,
                                    app.getString(R.string.update_allow_install),
                                    Toast.LENGTH_LONG).show());
                    return NEED_PERMISSION;
                } catch (Exception ignored) {
                    // Nogle TV-bokse har ikke tilladelsesskærmen; prøv
                    // installationsvinduet alligevel.
                }
            }
            ApkProvider.setApkPath(path);
            Uri uri = Uri.parse("content://com.nuvio.tv.apk/nuvio-update.apk");
            Intent intent = new Intent(Intent.ACTION_VIEW);
            intent.setDataAndType(uri, "application/vnd.android.package-archive");
            intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION
                    | Intent.FLAG_ACTIVITY_NEW_TASK);
            ctx.startActivity(intent);
            return OK;
        } catch (Exception e) {
            return FAILED;
        }
    }
}
