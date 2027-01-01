package ma.trtdigital.tvremote;

import android.app.Activity;
import android.graphics.Color;
import android.os.Bundle;
import android.view.Window;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;

/** trtTV Remote: the remote screen (assets/remote.html) in a full-screen web view. */
public class MainActivity extends Activity {
    private WebView web;

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        Window w = getWindow();
        w.setStatusBarColor(Color.rgb(5, 8, 12));
        w.setNavigationBarColor(Color.rgb(5, 8, 12));
        web = new WebView(this);
        web.setBackgroundColor(Color.rgb(5, 8, 12));
        WebSettings s = web.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setMediaPlaybackRequiresUserGesture(true);
        web.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView view, android.webkit.WebResourceRequest request) {
                // "trt://home" in the remote opens the full home screen on this phone.
                if ("trt".equals(request.getUrl().getScheme())) {
                    startActivity(new android.content.Intent(MainActivity.this, HomeActivity.class));
                    return true;
                }
                return false;
            }
        });
        web.addJavascriptInterface(new TvBridge(this, web), "TV");
        setContentView(web);
        if (saved != null) web.restoreState(saved);
        else web.loadUrl("file:///android_asset/remote.html");
    }

    @Override
    protected void onSaveInstanceState(Bundle out) {
        super.onSaveInstanceState(out);
        web.saveState(out);
    }

    @Override
    protected void onResume() {
        super.onResume();
        web.onResume();
        web.evaluateJavascript("window.appVisible && appVisible(true)", null);
    }

    @Override
    protected void onPause() {
        web.evaluateJavascript("window.appVisible && appVisible(false)", null);
        web.onPause();
        super.onPause();
    }

    @Override
    public void onBackPressed() {
        web.evaluateJavascript("window.goBack ? goBack() : false", value -> {
            if (!"true".equals(value)) MainActivity.super.onBackPressed();
        });
    }
}
