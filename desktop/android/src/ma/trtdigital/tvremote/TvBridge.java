package ma.trtdigital.tvremote;

import android.content.Context;
import android.content.SharedPreferences;
import android.net.wifi.WifiManager;
import android.webkit.JavascriptInterface;
import android.webkit.WebView;

import org.json.JSONArray;
import org.json.JSONObject;

import java.util.List;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * The page's window.TV: controls the LG TV straight from the phone on the home Wi-Fi.
 * Each call runs in the background and answers through window.tvDone(id, ok, message).
 */
final class TvBridge implements LgTv.Listener {
    static final String APP_ID = "ma.trtdigital.tvhome";
    private final Context context;
    private final WebView web;
    private final SharedPreferences prefs;
    private final ExecutorService worker = Executors.newSingleThreadExecutor();
    private LgTv tv;
    private long lastUse = 0;

    TvBridge(Context context, WebView web) {
        this.context = context.getApplicationContext();
        this.web = web;
        this.prefs = context.getSharedPreferences("tv", Context.MODE_PRIVATE);
    }

    private void js(String code) {
        web.post(() -> web.evaluateJavascript(code, null));
    }

    private void done(String id, boolean ok, String message) {
        js("window.tvDone && tvDone(" + JSONObject.quote(id) + "," + ok + "," + JSONObject.quote(message) + ")");
    }

    @Override
    public void note(String text) {
        js("window.tvNote && tvNote(" + JSONObject.quote(text) + ")");
    }

    @Override
    public void keyChanged(String key) {
        prefs.edit().putString("key:" + prefs.getString("ip", ""), key).apply();
    }

    @JavascriptInterface
    public String settings() {
        try {
            String ip = prefs.getString("ip", "");
            return new JSONObject().put("ip", ip).put("mac", prefs.getString("mac", ""))
                .put("paired", !prefs.getString("key:" + ip, "").isEmpty()).toString();
        } catch (Exception e) {
            return "{}";
        }
    }

    @JavascriptInterface
    public void save(String ip, String mac) {
        String old = prefs.getString("ip", "");
        prefs.edit().putString("ip", ip.trim()).putString("mac", mac.trim()).apply();
        if (!old.equals(ip.trim())) worker.execute(this::drop);
    }

    private void drop() {
        if (tv != null) tv.close();
        tv = null;
    }

    /** The open connection, reused for a minute so key presses are quick. */
    private LgTv tv() throws Exception {
        String ip = prefs.getString("ip", "");
        if (ip.isEmpty()) throw new Exception("Find or type your TV's address first (⚙)");
        if (tv != null && (!tv.ip.equals(ip) || System.currentTimeMillis() - lastUse > 60000)) drop();
        if (tv == null) tv = LgTv.connect(ip, prefs.getString("key:" + ip, null), this);
        lastUse = System.currentTimeMillis();
        return tv;
    }

    /** Opens the remote (from the home screen's gear button), on its connect page when not paired. */
    @JavascriptInterface
    public void openRemote() {
        android.content.Intent i = new android.content.Intent(context, MainActivity.class);
        i.addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK);
        context.startActivity(i);
    }

    @JavascriptInterface
    public void find(String id) {
        worker.execute(() -> {
            WifiManager wifi = (WifiManager) context.getSystemService(Context.WIFI_SERVICE);
            WifiManager.MulticastLock lock = wifi != null ? wifi.createMulticastLock("trt-find") : null;
            try {
                if (lock != null) lock.acquire();
                List<String> found = LgTv.find();
                done(id, !found.isEmpty(), found.isEmpty() ? "No LG TV found on this Wi-Fi (is it on?)" : new JSONArray(found).toString());
            } catch (Exception e) {
                done(id, false, String.valueOf(e.getMessage()));
            } finally {
                if (lock != null && lock.isHeld()) lock.release();
            }
        });
    }

    /** One command (the same names as the remote API). */
    @JavascriptInterface
    public void run(String id, String cmd, String argJson) {
        worker.execute(() -> {
            try {
                JSONObject arg = argJson == null || argJson.isEmpty() || "undefined".equals(argJson) ? new JSONObject() : new JSONObject(argJson);
                done(id, true, once(cmd, arg));
            } catch (UnsupportedOperationException needsApi) {
                done(id, false, "NEEDS_API");
            } catch (Exception first) {
                // A stale connection: connect again once.
                drop();
                try {
                    if ("tv.power_on".equals(cmd) || "tv.status".equals(cmd)) throw first;
                    JSONObject arg = argJson == null || argJson.isEmpty() || "undefined".equals(argJson) ? new JSONObject() : new JSONObject(argJson);
                    done(id, true, once(cmd, arg));
                } catch (Exception e) {
                    done(id, false, String.valueOf(e.getMessage()));
                }
            }
        });
    }

    private JSONObject launch(String app, JSONObject params) throws Exception {
        JSONObject p = new JSONObject().put("id", app);
        if (params != null) p.put("params", params);
        return p;
    }

    private String once(String cmd, JSONObject arg) throws Exception {
        switch (cmd) {
            case "tv.power_on":
                LgTv.wake(prefs.getString("ip", ""), prefs.getString("mac", ""));
                return "Wake signal sent";
            case "tv.pair": {
                tv();
                try {   // learn the MAC address for "power on"
                    JSONObject info = tv().call("com.webos.service.connectionmanager/getinfo", null);
                    JSONObject wifi = info.optJSONObject("wifiInfo"), wired = info.optJSONObject("wiredInfo");
                    String mac = wired != null && !wired.optString("macAddress").isEmpty() ? wired.optString("macAddress") : wifi != null ? wifi.optString("macAddress") : "";
                    if (!mac.isEmpty() && prefs.getString("mac", "").isEmpty()) prefs.edit().putString("mac", mac).apply();
                } catch (Exception ignored) { }
                return "Paired with the TV";
            }
            case "tv.status": {
                JSONObject r = new JSONObject();
                JSONObject vol = tv().call("audio/getVolume", null);
                JSONObject st = vol.optJSONObject("volumeStatus");
                if (st == null) st = vol;
                r.put("volume", st.opt("volume")).put("muted", st.optBoolean("muteStatus", st.optBoolean("muted")));
                try { r.put("app", tv().call("com.webos.applicationManager/getForegroundAppInfo", null).optString("appId")); } catch (Exception ignored) { }
                return r.toString();
            }
            case "tv.apps": {
                JSONObject r = new JSONObject();
                JSONArray apps = new JSONArray();
                JSONArray points = tv().call("com.webos.applicationManager/listLaunchPoints", null).optJSONArray("launchPoints");
                java.util.List<JSONObject> list = new java.util.ArrayList<>();
                for (int i = 0; points != null && i < points.length(); i++) list.add(points.getJSONObject(i));
                list.sort((a, b) -> a.optString("title").compareToIgnoreCase(b.optString("title")));
                for (JSONObject a : list) apps.put(new JSONObject().put("id", a.optString("id")).put("title", a.optString("title")));
                r.put("apps", apps);
                JSONArray inputs = new JSONArray();
                try {
                    JSONArray devices = tv().call("tv/getExternalInputList", null).optJSONArray("devices");
                    for (int i = 0; devices != null && i < devices.length(); i++) {
                        JSONObject d = devices.getJSONObject(i);
                        inputs.put(new JSONObject().put("id", d.optString("id")).put("label", d.optString("label", d.optString("id"))));
                    }
                } catch (Exception ignored) { }
                r.put("inputs", inputs);
                return r.toString();
            }
            case "tv.power_off": tv().call("system/turnOff", null); return "Turning the TV off";
            case "tv.volume_up": tv().call("audio/volumeUp", null); return volume();
            case "tv.volume_down": tv().call("audio/volumeDown", null); return volume();
            case "tv.volume_set": {
                int n = Math.max(0, Math.min(100, arg.optInt("n", 15)));
                tv().call("audio/setVolume", new JSONObject().put("volume", n));
                return "Volume " + n;
            }
            case "tv.mute": tv().call("audio/setMute", new JSONObject().put("mute", true)); return "Muted";
            case "tv.unmute": tv().call("audio/setMute", new JSONObject().put("mute", false)); return "Sound on";
            case "tv.play": tv().call("media.controls/play", null); return "Play";
            case "tv.pause": tv().call("media.controls/pause", null); return "Pause";
            case "tv.stop": tv().call("media.controls/stop", null); return "Stop";
            case "tv.key": {
                String k = arg.optString("name").toUpperCase();
                if (!k.matches("UP|DOWN|LEFT|RIGHT|ENTER|BACK|HOME|MENU|EXIT")) throw new Exception("Unknown key");
                tv().key(k);
                return k;
            }
            case "tv.home": tv().call("system.launcher/launch", launch(APP_ID, null)); return "Opening TRT Home";
            case "tv.ps5": tv().call("system.launcher/launch", launch("com.webos.app.hdmi1", null)); return "Switching to the PS5";
            case "tv.live": tv().call("system.launcher/launch", launch("com.webos.app.livetv", null)); return "Switching to Live TV";
            case "tv.launch": tv().call("system.launcher/launch", launch(arg.getString("id"), arg.optJSONObject("params"))); return "Opened";
            case "tv.open": tv().call("system.launcher/open", new JSONObject().put("target", arg.getString("url"))); return "Opened";
            case "tv.input": tv().call("tv/switchInput", new JSONObject().put("inputId", arg.getString("id"))); return "Input " + arg.getString("id");
            case "tv.message": {
                String t = arg.optString("text").trim();
                if (t.isEmpty()) throw new Exception("Empty message");
                tv().call("system.notifications/createToast", new JSONObject().put("message", t.length() > 200 ? t.substring(0, 200) : t));
                return "Message shown on the TV";
            }
            case "tv.open_url":
            case "tv.youtube": {
                String u = arg.optString("url").trim();
                if (!u.startsWith("http://") && !u.startsWith("https://")) throw new Exception("Give a web address");
                if ("tv.youtube".equals(cmd) || u.contains("youtube.com") || u.contains("youtu.be"))
                    tv().call("system.launcher/launch", launch("youtube.leanback.v4", new JSONObject().put("contentTarget", u)));
                else tv().call("system.launcher/open", new JSONObject().put("target", u));
                return "Opening it on the TV";
            }
            // The TV app understands these launch parameters (index.html readLaunch).
            case "app.quran.open": tv().call("system.launcher/launch", launch(APP_ID, new JSONObject().put("quran", true))); return "Quran opening on the TV";
            case "app.quran.close": tv().call("system.launcher/launch", launch(APP_ID, new JSONObject().put("quran", false))); return "Quran closing";
            case "app.adhan.preview": tv().call("system.launcher/launch", launch(APP_ID, new JSONObject().put("demo", true))); return "Adhan preview on the TV";
            case "app.intro": tv().call("system.launcher/launch", launch(APP_ID, new JSONObject().put("intro", true))); return "Today's aya on the TV";
        }
        throw new UnsupportedOperationException("NEEDS_API");
    }

    private String volume() {
        try {
            JSONObject vol = tv().call("audio/getVolume", null);
            JSONObject st = vol.optJSONObject("volumeStatus");
            return "Volume " + (st != null ? st.opt("volume") : vol.opt("volume"));
        } catch (Exception e) {
            return "Done";
        }
    }
}
