package com.nuvio.tv;

import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.media.AudioAttributes;
import android.media.MediaPlayer;
import android.net.Uri;
import android.os.Bundle;
import android.view.KeyEvent;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
import android.view.Window;
import android.view.WindowManager;
import android.widget.FrameLayout;
import android.widget.TextView;

import org.json.JSONObject;

import java.util.HashMap;
import java.util.Iterator;

/**
 * Enkel afspiller til Android TV baseret på platformens MediaPlayer.
 *
 * Den starter en stream-URL (med eventuelle HTTP-headere) på en SurfaceView.
 * Fjernbetjening: OK/Enter = pause/spil, venstre/højre = spol 10 sekunder,
 * Tilbage = stop. Den bruges fra Rust via den statiske start-metode.
 */
public class PlayerActivity extends Activity
        implements SurfaceHolder.Callback,
        MediaPlayer.OnPreparedListener,
        MediaPlayer.OnErrorListener,
        MediaPlayer.OnCompletionListener {

    private SurfaceView surfaceView;
    private MediaPlayer player;
    private TextView status;
    private String url;
    private String title;
    private final HashMap<String, String> headers = new HashMap<>();
    private boolean prepared = false;

    public static void start(Context ctx, String url, String headersJson, String title) {
        Intent intent = new Intent(ctx, PlayerActivity.class);
        intent.putExtra("url", url);
        intent.putExtra("headers", headersJson);
        intent.putExtra("title", title);
        intent.addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP);
        ctx.startActivity(intent);
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        requestWindowFeature(Window.FEATURE_NO_TITLE);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        getWindow().setFlags(
                WindowManager.LayoutParams.FLAG_FULLSCREEN,
                WindowManager.LayoutParams.FLAG_FULLSCREEN);

        url = getIntent().getStringExtra("url");
        title = getIntent().getStringExtra("title");
        String headersJson = getIntent().getStringExtra("headers");
        if (headersJson != null && !headersJson.isEmpty()) {
            try {
                JSONObject obj = new JSONObject(headersJson);
                Iterator<String> keys = obj.keys();
                while (keys.hasNext()) {
                    String key = keys.next();
                    headers.put(key, obj.optString(key));
                }
            } catch (Exception ignored) {
            }
        }

        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(0xFF000000);

        surfaceView = new SurfaceView(this);
        root.addView(surfaceView, new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT));

        status = new TextView(this);
        status.setTextColor(0xFFFFFFFF);
        status.setTextSize(20);
        status.setText(title != null && !title.isEmpty()
                ? title + "\n" + getString(R.string.player_loading)
                : getString(R.string.player_loading));
        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT,
                FrameLayout.LayoutParams.WRAP_CONTENT);
        lp.leftMargin = 64;
        lp.topMargin = 48;
        root.addView(status, lp);

        setContentView(root);
        surfaceView.getHolder().addCallback(this);
    }

    @Override
    public void surfaceCreated(SurfaceHolder holder) {
        startPlayer(holder);
    }

    private void startPlayer(SurfaceHolder holder) {
        if (player != null || url == null || url.isEmpty()) {
            if (url == null || url.isEmpty()) {
                showError(getString(R.string.player_no_url));
            }
            return;
        }
        try {
            player = new MediaPlayer();
            player.setAudioAttributes(new AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_MEDIA)
                    .setContentType(AudioAttributes.CONTENT_TYPE_MOVIE)
                    .build());
            player.setDisplay(holder);
            if (headers.isEmpty()) {
                player.setDataSource(url);
            } else {
                player.setDataSource(this, Uri.parse(url), headers);
            }
            player.setOnPreparedListener(this);
            player.setOnErrorListener(this);
            player.setOnCompletionListener(this);
            player.prepareAsync();
        } catch (Exception e) {
            showError(String.valueOf(e.getMessage()));
        }
    }

    @Override
    public void onPrepared(MediaPlayer mp) {
        prepared = true;
        status.setVisibility(View.GONE);
        mp.start();
    }

    @Override
    public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
    }

    @Override
    public void surfaceDestroyed(SurfaceHolder holder) {
    }

    @Override
    public boolean onError(MediaPlayer mp, int what, int extra) {
        showError(getString(R.string.player_error) + " (" + what + "/" + extra + ")");
        return true;
    }

    private void showError(String message) {
        status.setVisibility(View.VISIBLE);
        StringBuilder sb = new StringBuilder();
        if (title != null && !title.isEmpty()) {
            sb.append(title).append('\n');
        }
        if (message != null) {
            sb.append(message).append('\n');
        }
        sb.append(getString(R.string.player_back_hint));
        status.setText(sb.toString());
    }

    @Override
    public void onCompletion(MediaPlayer mp) {
        finish();
    }

    @Override
    public boolean onKeyDown(int keyCode, KeyEvent event) {
        if (keyCode == KeyEvent.KEYCODE_DPAD_CENTER
                || keyCode == KeyEvent.KEYCODE_ENTER
                || keyCode == KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE
                || keyCode == KeyEvent.KEYCODE_SPACE) {
            if (player != null && prepared) {
                try {
                    if (player.isPlaying()) {
                        player.pause();
                    } else {
                        player.start();
                    }
                } catch (Exception ignored) {
                }
                return true;
            }
        }
        if (keyCode == KeyEvent.KEYCODE_DPAD_LEFT || keyCode == KeyEvent.KEYCODE_MEDIA_REWIND) {
            seek(-10000);
            return true;
        }
        if (keyCode == KeyEvent.KEYCODE_DPAD_RIGHT || keyCode == KeyEvent.KEYCODE_MEDIA_FAST_FORWARD) {
            seek(10000);
            return true;
        }
        if (keyCode == KeyEvent.KEYCODE_BACK || keyCode == KeyEvent.KEYCODE_ESCAPE) {
            finish();
            return true;
        }
        return super.onKeyDown(keyCode, event);
    }

    private void seek(int deltaMs) {
        if (player == null || !prepared) {
            return;
        }
        try {
            int pos = player.getCurrentPosition() + deltaMs;
            if (pos < 0) {
                pos = 0;
            }
            int duration = player.getDuration();
            if (duration > 0 && pos > duration) {
                pos = duration;
            }
            player.seekTo(pos);
        } catch (Exception ignored) {
        }
    }

    @Override
    protected void onPause() {
        super.onPause();
        if (player != null && prepared) {
            try {
                if (player.isPlaying()) {
                    player.pause();
                }
            } catch (Exception ignored) {
            }
        }
    }

    @Override
    protected void onDestroy() {
        if (player != null) {
            try {
                player.release();
            } catch (Exception ignored) {
            }
            player = null;
        }
        super.onDestroy();
    }
}
