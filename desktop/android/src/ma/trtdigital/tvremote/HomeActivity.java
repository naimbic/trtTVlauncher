package ma.trtdigital.tvremote;

import android.app.Activity;
import android.graphics.Color;
import android.os.Bundle;
import android.view.Gravity;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;
import android.widget.Toast;

/**
 * TRT Home on the phone or an Android TV box: the TV app itself (assets/tv/index.html) in a 16:9
 * frame, full screen and landscape, with the screen kept on like a TV home screen.
 */
public class HomeActivity extends Activity {
    private WebView web;
    private long lastBack = 0;

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        final FrameLayout frame = new FrameLayout(this);
        frame.setBackgroundColor(Color.rgb(5, 8, 12));
        web = new WebView(this);
        web.setBackgroundColor(Color.rgb(5, 8, 12));
        WebSettings s = web.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        // The adhan and recitations start by themselves, as on the TV.
        s.setMediaPlaybackRequiresUserGesture(false);
        // The app reads its own files and fetches prayer times, weather and recitations like the TV does.
        s.setAllowFileAccess(true);
        s.setAllowFileAccessFromFileURLs(true);
        s.setAllowUniversalAccessFromFileURLs(true);
        web.addJavascriptInterface(new TvBridge(this, web), "TV");
        web.setWebViewClient(new WebViewClient() {
            @Override
            public void onPageFinished(WebView view, String url) {
                // The TV app asks webOS to open PS5, Live TV or settings through PalmServiceBridge;
                // on the phone the same buttons switch your paired LG TV.
                view.evaluateJavascript(
                    "(function(){if(window.PalmServiceBridge||!window.TV)return;var s=JSON.parse(TV.settings()||'{}');"
                    + "var n=0,waiting={};window.tvDone=function(id,ok,msg){var b=waiting[id];delete waiting[id];"
                    + "if(b&&b.onservicecallback)b.onservicecallback(JSON.stringify({returnValue:ok,errorText:msg}));};"
                    + "window.PalmServiceBridge=function(){var self=this;this.call=function(uri,params){var p={};try{p=JSON.parse(params||'{}');}catch(e){}"
                    + "var id='p'+(++n);waiting[id]=self;if(p.id==='com.palm.app.settings'||!JSON.parse(TV.settings()||'{}').ip){TV.openRemote();return;}if(/applicationManager\\/launch/.test(uri)){"
                    + "if(p.id==='com.webos.app.browser'&&p.params&&p.params.target)TV.run(id,'tv.open',JSON.stringify({url:p.params.target}));"
                    + "else TV.run(id,'tv.launch',JSON.stringify({id:p.id,params:p.params||{}}));}else window.tvDone(id,false,'not on the phone');};};})()",
                    null);
            }
        });
        frame.addView(web, new FrameLayout.LayoutParams(1, 1, Gravity.CENTER));
        // Keep the page 16:9 like the TV: its whole layout is measured in screen widths.
        frame.addOnLayoutChangeListener((v, l, t, r, b, ol, ot, or, ob) -> {
            int w = r - l, h = b - t;
            int fw = Math.min(w, h * 16 / 9), fh = fw * 9 / 16;
            FrameLayout.LayoutParams p = (FrameLayout.LayoutParams) web.getLayoutParams();
            if (p.width != fw || p.height != fh) {
                p.width = fw;
                p.height = fh;
                web.post(() -> web.setLayoutParams(p));
            }
        });
        setContentView(frame);
        if (saved != null) web.restoreState(saved);
        else web.loadUrl("file:///android_asset/tv/index.html");
    }

    @Override
    public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if (focused && android.os.Build.VERSION.SDK_INT >= 30) {
            WindowInsetsController c = getWindow().getInsetsController();
            if (c != null) {
                c.hide(WindowInsets.Type.systemBars());
                c.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
            }
        } else if (focused) {
            getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_FULLSCREEN
                | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY);
        }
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
    }

    @Override
    protected void onPause() {
        web.onPause();
        super.onPause();
    }

    /** Back works like the TV remote's Back (closes the adhan, Quran, menus); twice quickly leaves. */
    @Override
    public void onBackPressed() {
        long now = System.currentTimeMillis();
        if (now - lastBack < 1800) {
            super.onBackPressed();
            return;
        }
        lastBack = now;
        web.evaluateJavascript(
            "(function(){var e=new KeyboardEvent('keydown',{bubbles:true,cancelable:true});"
                + "Object.defineProperty(e,'keyCode',{get:function(){return 27;}});document.dispatchEvent(e);})()",
            null);
        Toast.makeText(this, "Press back again to leave", Toast.LENGTH_SHORT).show();
    }

    @Override
    protected void onDestroy() {
        web.destroy();
        super.onDestroy();
    }
}
