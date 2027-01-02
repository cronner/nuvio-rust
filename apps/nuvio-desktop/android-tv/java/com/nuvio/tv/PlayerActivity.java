package com.nuvio.tv;

import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.graphics.Color;
import android.graphics.Typeface;
import android.media.AudioAttributes;
import android.media.MediaPlayer;
import android.net.Uri;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
import android.view.Window;
import android.view.WindowManager;
import android.widget.FrameLayout;
import android.widget.TextView;

import org.json.JSONArray;
import org.json.JSONObject;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.Iterator;
import java.util.List;

/**
 * Indbygget afspiller til Android TV baseret på platformens MediaPlayer.
 *
 * Den starter en stream-URL (med eventuelle HTTP-headere) på en SurfaceView og
 * melder fremskridt tilbage til Rust via nativeEvent, så TV-appen kan gemme
 * positioner, sende scrobble til Trakt/Simkl/Floppy og starte næste afsnit.
 *
 * Fjernbetjening:
 *   OK/Enter        pause/spil
 *   Venstre/højre   spol 10 sekunder
 *   Op              skift lydspor
 *   Ned             undertekster til/fra
 *   Tilbage         stop
 *
 * Undertekster hentes i Rust og sendes ind via setSubtitles. Lydsporet vælges
 * automatisk ud fra de foretrukne sprog.
 */
public class PlayerActivity extends Activity
        implements SurfaceHolder.Callback,
        MediaPlayer.OnPreparedListener,
        MediaPlayer.OnErrorListener,
        MediaPlayer.OnCompletionListener {

    /** Hændelser til Rust: 0 startet, 1 pause, 2 fortsat, 3 position, 4 slut, 5 stoppet. */
    private static native void nativeEvent(int kind, long token, long positionMs, long durationMs);

    private static final int TICK_MS = 250;
    private static final int EVENT_INTERVAL_MS = 5000;

    private static volatile PlayerActivity active;

    private final Handler handler = new Handler(Looper.getMainLooper());

    private SurfaceView surfaceView;
    private MediaPlayer player;
    private TextView status;
    private TextView subtitleView;
    private TextView osdView;
    private String url;
    private String title;
    private final HashMap<String, String> headers = new HashMap<>();
    private final List<String> preferredAudio = new ArrayList<>();
    private boolean prepared = false;
    private boolean terminalSent = false;
    private boolean leaving = false;
    private boolean pausedByKey = false;
    private boolean pausedByPlayer = false;

    private long token = 0;
    private long startMs = 0;
    private int lastPosMs = 0;
    private int lastDurMs = 0;
    private long lastEventWall = 0;

    // Undertekster
    private static final class Cue {
        final int start;
        final int end;
        final String text;

        Cue(int start, int end, String text) {
            this.start = start;
            this.end = end;
            this.text = text;
        }
    }

    private final List<Cue> cues = new ArrayList<>();
    private boolean subtitlesLoaded = false;
    private boolean subtitleVisible = true;

    // Stil (standardværdier overskrives af setSubtitles)
    private float fontSizeSp = 20f;
    private boolean bold = false;
    private boolean outline = true;
    private boolean shadow = true;
    private int textColor = 0xFFFFFFFF;
    private int outlineColor = 0xFF000000;
    private int backgroundColor = 0;
    private int bottomOffset = 24;
    private String fontName = "";

    // Lydspor
    private final List<Integer> audioTracks = new ArrayList<>();
    private final List<String> audioLanguages = new ArrayList<>();
    private int audioIndex = -1;

    private int osdSeq = 0;

    private final Runnable ticker = new Runnable() {
        @Override
        public void run() {
            if (player == null || !prepared) {
                return;
            }
            try {
                int pos = currentPosition();
                int dur = duration();
                lastPosMs = pos;
                if (dur > 0) {
                    lastDurMs = dur;
                }
                updateSubtitleView(pos);
                long now = System.currentTimeMillis();
                if (player.isPlaying() && now - lastEventWall >= EVENT_INTERVAL_MS) {
                    lastEventWall = now;
                    sendEvent(3, pos, lastDurMs);
                }
            } catch (Exception ignored) {
            }
            handler.postDelayed(this, TICK_MS);
        }
    };

    public static void start(
            Context ctx,
            String url,
            String headersJson,
            String title,
            long startMs,
            long token,
            String audioLangs) {
        Intent intent = new Intent(ctx, PlayerActivity.class);
        intent.putExtra("url", url);
        intent.putExtra("headers", headersJson);
        intent.putExtra("title", title);
        intent.putExtra("startMs", startMs);
        intent.putExtra("token", token);
        intent.putExtra("audioLangs", audioLangs);
        intent.addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP);
        ctx.startActivity(intent);
    }

    /** Kaldes fra Rust, når undertekster og stil er hentet. */
    public static void setSubtitles(long token, String cuesJson, String styleJson) {
        final PlayerActivity current = active;
        if (current == null || current.token != token) {
            return;
        }
        current.runOnUiThread(() -> current.applySubtitles(cuesJson, styleJson));
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        requestWindowFeature(Window.FEATURE_NO_TITLE);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        getWindow().setFlags(
                WindowManager.LayoutParams.FLAG_FULLSCREEN,
                WindowManager.LayoutParams.FLAG_FULLSCREEN);

        active = this;
        url = getIntent().getStringExtra("url");
        title = getIntent().getStringExtra("title");
        token = getIntent().getLongExtra("token", 0);
        startMs = Math.max(0, getIntent().getLongExtra("startMs", 0));
        String audioLangs = getIntent().getStringExtra("audioLangs");
        if (audioLangs != null) {
            for (String part : audioLangs.split(",")) {
                String trimmed = part.trim().toLowerCase();
                if (!trimmed.isEmpty()) {
                    preferredAudio.add(trimmed);
                }
            }
        }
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
        root.setKeepScreenOn(true);

        surfaceView = new SurfaceView(this);
        root.addView(surfaceView, new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT));

        subtitleView = new TextView(this);
        subtitleView.setTextColor(textColor);
        subtitleView.setTextSize(TypedValue.COMPLEX_UNIT_SP, fontSizeSp);
        subtitleView.setGravity(Gravity.CENTER);
        subtitleView.setVisibility(View.GONE);
        FrameLayout.LayoutParams subLp = new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.WRAP_CONTENT);
        subLp.gravity = Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL;
        subLp.bottomMargin = dp(bottomOffset + 20);
        subLp.leftMargin = dp(48);
        subLp.rightMargin = dp(48);
        root.addView(subtitleView, subLp);

        osdView = new TextView(this);
        osdView.setTextColor(0xFFFFFFFF);
        osdView.setTextSize(TypedValue.COMPLEX_UNIT_SP, 18f);
        osdView.setBackgroundColor(0xAA000000);
        osdView.setPadding(dp(20), dp(8), dp(20), dp(8));
        osdView.setVisibility(View.GONE);
        FrameLayout.LayoutParams osdLp = new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT,
                FrameLayout.LayoutParams.WRAP_CONTENT);
        osdLp.gravity = Gravity.TOP | Gravity.CENTER_HORIZONTAL;
        osdLp.topMargin = dp(32);
        root.addView(osdView, osdLp);

        status = new TextView(this);
        status.setTextColor(0xFFFFFFFF);
        status.setTextSize(20);
        status.setText(title != null && !title.isEmpty()
                ? title + "\n" + getString(R.string.player_loading)
                : getString(R.string.player_loading));
        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT,
                FrameLayout.LayoutParams.WRAP_CONTENT);
        lp.leftMargin = dp(64);
        lp.topMargin = dp(48);
        root.addView(status, lp);

        setContentView(root);
        surfaceView.getHolder().addCallback(this);
    }

    private int dp(int value) {
        return Math.round(TypedValue.applyDimension(
                TypedValue.COMPLEX_UNIT_DIP, value, getResources().getDisplayMetrics()));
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
        int dur = duration();
        lastDurMs = dur;
        if (startMs > 0) {
            long target = startMs;
            if (dur > 0) {
                target = Math.min(target, Math.max(0, dur - 1000));
            }
            if (target > 0) {
                try {
                    mp.seekTo((int) target);
                } catch (Exception ignored) {
                }
            }
        }
        applyPreferredAudioTrack();
        try {
            mp.start();
        } catch (Exception ignored) {
        }
        pausedByKey = false;
        pausedByPlayer = false;
        lastEventWall = System.currentTimeMillis();
        if (startMs > 0) {
            // Rapportér genoptagelsespunktet, ikke den gamle position lige efter seekTo.
            lastPosMs = (int) (dur > 0 ? Math.min(startMs, Math.max(0, dur - 1000)) : startMs);
        } else {
            lastPosMs = currentPosition();
        }
        sendEvent(0, lastPosMs, lastDurMs);
        if (startMs > 0) {
            showOsd(getString(R.string.player_resume, formatClock((int) startMs)));
        }
        handler.removeCallbacks(ticker);
        handler.post(ticker);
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
        lastPosMs = Math.max(lastPosMs, lastDurMs);
        if (lastDurMs > 0) {
            lastPosMs = lastDurMs;
        }
        terminalSent = true;
        leaving = true;
        sendEvent(4, lastPosMs, lastDurMs);
        finish();
    }

    @Override
    public boolean onKeyDown(int keyCode, KeyEvent event) {
        if (keyCode == KeyEvent.KEYCODE_DPAD_CENTER
                || keyCode == KeyEvent.KEYCODE_ENTER
                || keyCode == KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE
                || keyCode == KeyEvent.KEYCODE_SPACE) {
            togglePlayPause();
            return true;
        }
        if (keyCode == KeyEvent.KEYCODE_DPAD_LEFT || keyCode == KeyEvent.KEYCODE_MEDIA_REWIND) {
            seek(-10000);
            return true;
        }
        if (keyCode == KeyEvent.KEYCODE_DPAD_RIGHT
                || keyCode == KeyEvent.KEYCODE_MEDIA_FAST_FORWARD) {
            seek(10000);
            return true;
        }
        if (keyCode == KeyEvent.KEYCODE_DPAD_UP) {
            cycleAudioTrack();
            return true;
        }
        if (keyCode == KeyEvent.KEYCODE_DPAD_DOWN) {
            toggleSubtitles();
            return true;
        }
        if (keyCode == KeyEvent.KEYCODE_BACK || keyCode == KeyEvent.KEYCODE_ESCAPE) {
            leaving = true;
            finish();
            return true;
        }
        return super.onKeyDown(keyCode, event);
    }

    private void togglePlayPause() {
        if (player == null || !prepared) {
            return;
        }
        try {
            if (player.isPlaying()) {
                player.pause();
                pausedByKey = true;
                sendEvent(1, currentPosition(), lastDurMs);
            } else {
                player.start();
                boolean wasPaused = pausedByKey || pausedByPlayer;
                pausedByKey = false;
                pausedByPlayer = false;
                if (wasPaused) {
                    sendEvent(2, currentPosition(), lastDurMs);
                }
            }
        } catch (Exception ignored) {
        }
    }

    private void seek(int deltaMs) {
        if (player == null || !prepared) {
            return;
        }
        try {
            int pos = currentPosition() + deltaMs;
            if (pos < 0) {
                pos = 0;
            }
            int duration = duration();
            if (duration > 0 && pos > duration) {
                pos = duration;
            }
            player.seekTo(pos);
            lastPosMs = pos;
            updateSubtitleView(pos);
        } catch (Exception ignored) {
        }
    }

    // ----- lydspor -----

    private void applyPreferredAudioTrack() {
        audioTracks.clear();
        audioLanguages.clear();
        audioIndex = -1;
        if (player == null) {
            return;
        }
        MediaPlayer.TrackInfo[] infos;
        try {
            infos = player.getTrackInfo();
        } catch (Exception e) {
            return;
        }
        if (infos == null) {
            return;
        }
        for (int t = 0; t < infos.length; t++) {
            MediaPlayer.TrackInfo info = infos[t];
            if (info == null) {
                continue;
            }
            try {
                if (info.getTrackType() != MediaPlayer.TrackInfo.MEDIA_TRACK_TYPE_AUDIO) {
                    continue;
                }
            } catch (Exception e) {
                continue;
            }
            String lang = "";
            try {
                String raw = info.getLanguage();
                if (raw != null && !raw.equalsIgnoreCase("und")) {
                    lang = raw.trim();
                }
            } catch (Exception ignored) {
            }
            // selectTrack tager indekset i listen fra getTrackInfo().
            audioTracks.add(t);
            audioLanguages.add(lang);
        }
        if (audioTracks.isEmpty()) {
            return;
        }
        int chosen = 0;
        boolean matched = false;
        for (int p = 0; p < preferredAudio.size() && !matched; p++) {
            String want = normalizeLang(preferredAudio.get(p));
            if (want.isEmpty()) {
                continue;
            }
            for (int i = 0; i < audioLanguages.size(); i++) {
                if (want.equals(normalizeLang(audioLanguages.get(i)))) {
                    chosen = i;
                    matched = true;
                    break;
                }
            }
        }
        if (!matched && !preferredAudio.isEmpty()) {
            // Intet sprog matchede: behold spillerens standards spor.
            return;
        }
        audioIndex = chosen;
        try {
            player.selectTrack(audioTracks.get(chosen));
        } catch (Exception e) {
            audioIndex = -1;
        }
    }

    private void cycleAudioTrack() {
        if (player == null || !prepared) {
            return;
        }
        if (audioTracks.isEmpty()) {
            showOsd(getString(R.string.player_audio_none));
            return;
        }
        int next = (audioIndex + 1) % audioTracks.size();
        try {
            player.selectTrack(audioTracks.get(next));
            audioIndex = next;
        } catch (Exception e) {
            return;
        }
        String lang = audioLanguages.get(next);
        String label = lang.isEmpty()
                ? getString(R.string.player_audio_default)
                : languageName(lang);
        showOsd(getString(R.string.player_audio_track, label));
    }

    private static String normalizeLang(String raw) {
        if (raw == null) {
            return "";
        }
        String value = raw.trim().toLowerCase();
        int cut = value.length();
        for (int i = 0; i < value.length(); i++) {
            char c = value.charAt(i);
            if (c == '-' || c == '_' || c == ' ') {
                cut = i;
                break;
            }
        }
        String head = value.substring(0, cut);
        switch (head) {
            case "da":
            case "dan":
            case "dansk":
            case "danish":
                return "dan";
            case "en":
            case "eng":
            case "engelsk":
            case "english":
                return "eng";
            case "no":
            case "nb":
            case "nn":
            case "nor":
            case "norsk":
            case "norwegian":
                return "nor";
            case "sv":
            case "swe":
            case "svensk":
            case "swedish":
                return "swe";
            case "de":
            case "deu":
            case "ger":
            case "tysk":
            case "german":
                return "deu";
            case "fr":
            case "fra":
            case "fre":
            case "fransk":
            case "french":
                return "fra";
            case "es":
            case "spa":
            case "spansk":
            case "spanish":
                return "spa";
            case "it":
            case "ita":
            case "italiensk":
            case "italian":
                return "ita";
            case "nl":
            case "nld":
            case "dut":
            case "hollandsk":
            case "dutch":
                return "nld";
            case "pl":
            case "pol":
            case "polsk":
            case "polish":
                return "pol";
            case "pt":
            case "por":
            case "portugisisk":
            case "portuguese":
                return "por";
            case "fi":
            case "fin":
            case "finsk":
            case "finnish":
                return "fin";
            case "ja":
            case "jpn":
            case "japansk":
            case "japanese":
                return "jpn";
            case "ko":
            case "kor":
            case "koreansk":
            case "korean":
                return "kor";
            case "zh":
            case "zho":
            case "chi":
            case "kinesisk":
            case "chinese":
                return "zho";
            case "ru":
            case "rus":
            case "russisk":
            case "russian":
                return "rus";
            case "tr":
            case "tur":
            case "tyrkisk":
            case "turkish":
                return "tur";
            default:
                return head;
        }
    }

    private static String languageName(String raw) {
        String code = normalizeLang(raw);
        switch (code) {
            case "dan":
                return "Dansk";
            case "eng":
                return "Engelsk";
            case "nor":
                return "Norsk";
            case "swe":
                return "Svensk";
            case "deu":
                return "Tysk";
            case "fra":
                return "Fransk";
            case "spa":
                return "Spansk";
            case "ita":
                return "Italiensk";
            case "nld":
                return "Hollandsk";
            case "pol":
                return "Polsk";
            case "por":
                return "Portugisisk";
            case "fin":
                return "Finsk";
            case "jpn":
                return "Japansk";
            case "kor":
                return "Koreansk";
            case "zho":
                return "Kinesisk";
            case "rus":
                return "Russisk";
            case "tur":
                return "Tyrkisk";
            default:
                return raw.toUpperCase();
        }
    }

    // ----- undertekster -----

    private void toggleSubtitles() {
        if (!subtitlesLoaded) {
            showOsd(getString(R.string.player_subs_none));
            return;
        }
        subtitleVisible = !subtitleVisible;
        updateSubtitleView(currentPosition());
        showOsd(getString(subtitleVisible
                ? R.string.player_subs_on
                : R.string.player_subs_off));
    }

    private void applySubtitles(String cuesJson, String styleJson) {
        try {
            if (styleJson != null && !styleJson.isEmpty()) {
                JSONObject style = new JSONObject(styleJson);
                fontSizeSp = (float) style.optDouble("fontSizeSp", fontSizeSp);
                bold = style.optBoolean("bold", bold);
                outline = style.optBoolean("outline", outline);
                shadow = style.optBoolean("shadow", shadow);
                textColor = parseColor(style.optString("textColor", ""), textColor);
                outlineColor = parseColor(style.optString("outlineColor", ""), outlineColor);
                String bg = style.optString("background", "");
                backgroundColor = bg.isEmpty() ? 0 : parseColor(bg, 0);
                bottomOffset = style.optInt("bottomOffset", bottomOffset);
                fontName = style.optString("fontName", "");
            }
            cues.clear();
            JSONArray array = new JSONArray(cuesJson);
            for (int i = 0; i < array.length(); i++) {
                JSONObject obj = array.optJSONObject(i);
                if (obj == null) {
                    continue;
                }
                long start = obj.optLong("start", 0);
                long end = obj.optLong("end", start + 3000);
                String text = obj.optString("text", "");
                if (text.isEmpty() || end <= start) {
                    continue;
                }
                cues.add(new Cue((int) start, (int) end, text));
            }
            applySubtitleStyle();
            subtitlesLoaded = !cues.isEmpty();
            if (subtitlesLoaded) {
                updateSubtitleView(currentPosition());
            } else {
                subtitleView.setVisibility(View.GONE);
            }
        } catch (Exception ignored) {
            subtitlesLoaded = false;
        }
    }

    private static int parseColor(String value, int fallback) {
        if (value == null || value.trim().isEmpty()) {
            return fallback;
        }
        try {
            return Color.parseColor(value.trim());
        } catch (Exception e) {
            return fallback;
        }
    }

    private void applySubtitleStyle() {
        subtitleView.setTextColor(textColor);
        float size = Math.max(10f, Math.min(60f, fontSizeSp));
        subtitleView.setTextSize(TypedValue.COMPLEX_UNIT_SP, size);
        Typeface base;
        String font = fontName == null ? "" : fontName.toLowerCase();
        if (font.contains("verdana")) {
            base = Typeface.create("sans-serif", bold ? Typeface.BOLD : Typeface.NORMAL);
        } else if (font.contains("arial")) {
            base = Typeface.create("sans-serif", bold ? Typeface.BOLD : Typeface.NORMAL);
        } else if (font.contains("segoe")) {
            base = Typeface.create("sans-serif", bold ? Typeface.BOLD : Typeface.NORMAL);
        } else {
            base = bold ? Typeface.DEFAULT_BOLD : Typeface.DEFAULT;
        }
        subtitleView.setTypeface(base);
        float radius = outline
                ? Math.max(2f, size / 8f)
                : (shadow ? 2f : 0f);
        int shadowColor = outline ? outlineColor : (shadow ? 0xCC000000 : Color.TRANSPARENT);
        subtitleView.setShadowLayer(radius, 0f, (shadow && !outline) ? 2f : 0f, shadowColor);
        if (backgroundColor != 0) {
            subtitleView.setBackgroundColor(backgroundColor);
            subtitleView.setPadding(dp(12), dp(4), dp(12), dp(4));
        } else {
            subtitleView.setBackgroundColor(Color.TRANSPARENT);
            subtitleView.setPadding(0, 0, 0, 0);
        }
        FrameLayout.LayoutParams lp = (FrameLayout.LayoutParams) subtitleView.getLayoutParams();
        if (lp != null) {
            lp.bottomMargin = dp(Math.max(0, bottomOffset) + 20);
            subtitleView.setLayoutParams(lp);
        }
    }

    private void updateSubtitleView(int posMs) {
        if (!subtitlesLoaded || !subtitleVisible || cues.isEmpty()) {
            if (subtitleView.getVisibility() != View.GONE) {
                subtitleView.setVisibility(View.GONE);
            }
            return;
        }
        Cue current = null;
        for (Cue cue : cues) {
            if (cue.start > posMs) {
                break;
            }
            if (posMs < cue.end) {
                current = cue;
            }
        }
        if (current == null) {
            if (subtitleView.getVisibility() != View.GONE) {
                subtitleView.setVisibility(View.GONE);
            }
        } else {
            if (!current.text.contentEquals(subtitleView.getText())) {
                subtitleView.setText(current.text);
            }
            if (subtitleView.getVisibility() != View.VISIBLE) {
                subtitleView.setVisibility(View.VISIBLE);
            }
        }
    }

    // ----- fælles -----

    private void showOsd(String message) {
        if (osdView == null || message == null || message.isEmpty()) {
            return;
        }
        osdView.setText(message);
        osdView.setVisibility(View.VISIBLE);
        osdSeq++;
        final int seq = osdSeq;
        handler.postDelayed(() -> {
            if (seq == osdSeq && osdView != null) {
                osdView.setVisibility(View.GONE);
            }
        }, 2500);
    }

    private int currentPosition() {
        if (player != null && prepared) {
            try {
                lastPosMs = player.getCurrentPosition();
            } catch (Exception ignored) {
            }
        }
        return lastPosMs;
    }

    private int duration() {
        if (player != null) {
            try {
                int d = player.getDuration();
                if (d > 0) {
                    lastDurMs = d;
                }
            } catch (Exception ignored) {
            }
        }
        return lastDurMs;
    }

    private static String formatClock(int ms) {
        int total = Math.max(0, ms) / 1000;
        int h = total / 3600;
        int m = (total % 3600) / 60;
        int s = total % 60;
        if (h > 0) {
            return String.format("%d:%02d:%02d", h, m, s);
        }
        return String.format("%d:%02d", m, s);
    }

    private void sendEvent(int kind, int positionMs, int durationMs) {
        if (token == 0) {
            // Live-TV har ingen session og gemmer ikke fremskridt.
            return;
        }
        try {
            nativeEvent(kind, token, Math.max(0, positionMs), Math.max(0, durationMs));
        } catch (Throwable ignored) {
        }
    }

    @Override
    protected void onPause() {
        super.onPause();
        if (player != null && prepared && !terminalSent) {
            try {
                if (player.isPlaying()) {
                    player.pause();
                    pausedByPlayer = true;
                    if (!leaving) {
                        sendEvent(1, currentPosition(), lastDurMs);
                    }
                }
            } catch (Exception ignored) {
            }
        }
    }

    @Override
    protected void onDestroy() {
        handler.removeCallbacks(ticker);
        if (player != null && prepared && !terminalSent) {
            terminalSent = true;
            sendEvent(5, currentPosition(), lastDurMs);
        }
        if (player != null) {
            try {
                player.release();
            } catch (Exception ignored) {
            }
            player = null;
        }
        if (active == this) {
            active = null;
        }
        super.onDestroy();
    }
}
