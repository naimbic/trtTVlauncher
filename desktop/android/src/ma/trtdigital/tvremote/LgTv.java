package ma.trtdigital.tvremote;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.IOException;
import java.io.OutputStream;
import java.net.DatagramPacket;
import java.net.DatagramSocket;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.net.SocketTimeoutException;
import java.net.URI;
import java.nio.charset.StandardCharsets;
import java.security.SecureRandom;
import java.security.cert.X509Certificate;
import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;

import javax.net.ssl.SSLContext;
import javax.net.ssl.SSLSocket;
import javax.net.ssl.TrustManager;
import javax.net.ssl.X509TrustManager;

/**
 * Talks to an LG webOS TV on the home network, the way the `tv` script does: its websocket API
 * (wss :3001 with the TV's self-signed certificate, then ws :3000), pairing with a saved client key,
 * "ssap://" calls, the pointer socket for remote keys, Wake-on-LAN, and finding the TV (SSDP).
 */
final class LgTv {
    static final String[] PERMISSIONS = {
        "LAUNCH", "LAUNCH_WEBAPP", "APP_TO_APP", "CLOSE", "CONTROL_AUDIO", "CONTROL_POWER", "CONTROL_INPUT_TV",
        "CONTROL_INPUT_MEDIA_PLAYBACK", "CONTROL_INPUT_TEXT", "CONTROL_MOUSE_AND_KEYBOARD", "CONTROL_INPUT_JOYSTICK",
        "READ_INSTALLED_APPS", "READ_RUNNING_APPS", "READ_INPUT_DEVICE_LIST", "READ_CURRENT_CHANNEL",
        "READ_TV_CHANNEL_LIST", "WRITE_NOTIFICATION_TOAST",
    };

    interface Listener {
        void note(String text);
        void keyChanged(String key);
    }

    /** A minimal websocket client: text frames, masked, answers pings. */
    static final class Ws {
        private final Socket socket;
        private final DataInputStream in;
        private final OutputStream out;
        private final SecureRandom random = new SecureRandom();

        Ws(String url, int timeoutMs) throws IOException {
            URI u = URI.create(url);
            boolean secure = "wss".equals(u.getScheme());
            int port = u.getPort() > 0 ? u.getPort() : (secure ? 443 : 80);
            Socket raw = new Socket();
            raw.connect(new InetSocketAddress(u.getHost(), port), timeoutMs);
            raw.setSoTimeout(timeoutMs);
            Socket s = raw;
            if (secure) {
                try {
                    // The TV uses a self-signed certificate, so it can't be verified (as in the tv script).
                    TrustManager[] all = {new X509TrustManager() {
                        public void checkClientTrusted(X509Certificate[] c, String a) {}
                        public void checkServerTrusted(X509Certificate[] c, String a) {}
                        public X509Certificate[] getAcceptedIssuers() { return new X509Certificate[0]; }
                    }};
                    SSLContext ctx = SSLContext.getInstance("TLS");
                    ctx.init(null, all, random);
                    SSLSocket ssl = (SSLSocket) ctx.getSocketFactory().createSocket(raw, u.getHost(), port, true);
                    ssl.startHandshake();
                    s = ssl;
                } catch (IOException e) {
                    raw.close();
                    throw e;
                } catch (Exception e) {
                    raw.close();
                    throw new IOException(e);
                }
            }
            socket = s;
            in = new DataInputStream(s.getInputStream());
            out = s.getOutputStream();
            byte[] key = new byte[16];
            random.nextBytes(key);
            String path = (u.getRawPath() == null || u.getRawPath().isEmpty() ? "/" : u.getRawPath())
                + (u.getRawQuery() != null ? "?" + u.getRawQuery() : "");
            String req = "GET " + path + " HTTP/1.1\r\nHost: " + u.getHost() + ":" + port
                + "\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: "
                + android.util.Base64.encodeToString(key, android.util.Base64.NO_WRAP)
                + "\r\nSec-WebSocket-Version: 13\r\n\r\n";
            out.write(req.getBytes(StandardCharsets.US_ASCII));
            out.flush();
            String status = line();
            if (!status.contains("101")) throw new IOException("TV refused the connection: " + status);
            while (!line().isEmpty()) { /* headers */ }
        }

        private String line() throws IOException {
            ByteArrayOutputStream b = new ByteArrayOutputStream();
            int c;
            while ((c = in.read()) != -1 && c != '\n') if (c != '\r') b.write(c);
            if (c == -1 && b.size() == 0) throw new IOException("TV closed the connection");
            return b.toString("US-ASCII");
        }

        void setTimeout(int ms) throws IOException { socket.setSoTimeout(ms); }

        synchronized void frame(byte[] data, int opcode) throws IOException {
            ByteArrayOutputStream f = new ByteArrayOutputStream();
            f.write(0x80 | opcode);
            int n = data.length;
            if (n < 126) f.write(0x80 | n);
            else if (n < 65536) { f.write(0x80 | 126); f.write(n >> 8); f.write(n & 255); }
            else { f.write(0x80 | 127); for (int i = 7; i >= 0; i--) f.write((int) (((long) n >> (8 * i)) & 255)); }
            byte[] mask = new byte[4];
            random.nextBytes(mask);
            f.write(mask);
            for (int i = 0; i < n; i++) f.write(data[i] ^ mask[i % 4]);
            out.write(f.toByteArray());
            out.flush();
        }

        void send(String text) throws IOException { frame(text.getBytes(StandardCharsets.UTF_8), 1); }

        String recv() throws IOException {
            ByteArrayOutputStream message = new ByteArrayOutputStream();
            while (true) {
                int b0 = in.readUnsignedByte(), b1 = in.readUnsignedByte();
                long n = b1 & 0x7f;
                if (n == 126) n = in.readUnsignedShort();
                else if (n == 127) n = in.readLong();
                byte[] mask = null;
                if ((b1 & 0x80) != 0) { mask = new byte[4]; in.readFully(mask); }
                byte[] data = new byte[(int) n];
                in.readFully(data);
                if (mask != null) for (int i = 0; i < data.length; i++) data[i] ^= mask[i % 4];
                int op = b0 & 0x0f;
                if (op == 8) throw new IOException("TV closed the connection");
                if (op == 9) { frame(data, 10); continue; }
                if (op == 10) continue;
                message.write(data);
                if ((b0 & 0x80) != 0) return message.toString("UTF-8");
            }
        }

        void close() { try { socket.close(); } catch (IOException ignored) {} }
    }

    private final Ws ws;
    private Ws pointer;
    private int count = 0;
    final String ip;

    private LgTv(String ip, Ws ws) { this.ip = ip; this.ws = ws; }

    /** Connect and register; `key` is the saved client key or null (then the TV asks to accept). */
    static LgTv connect(String ip, String key, Listener listener) throws Exception {
        Ws ws;
        try {
            ws = new Ws("wss://" + ip + ":3001/", 6000);
        } catch (IOException e) {
            ws = new Ws("ws://" + ip + ":3000/", 6000);
        }
        LgTv tv = new LgTv(ip, ws);
        tv.register(key, listener);
        return tv;
    }

    private void register(String key, Listener listener) throws Exception {
        JSONObject manifest = new JSONObject().put("manifestVersion", 1).put("permissions", new JSONArray(PERMISSIONS));
        JSONObject payload = new JSONObject().put("forcePairing", false).put("pairingType", "PROMPT").put("manifest", manifest);
        if (key != null && !key.isEmpty()) payload.put("client-key", key);
        ws.send(new JSONObject().put("type", "register").put("id", "register").put("payload", payload).toString());
        long until = System.currentTimeMillis() + 90000;
        while (true) {
            JSONObject reply;
            try {
                reply = new JSONObject(ws.recv());
            } catch (SocketTimeoutException e) {
                if (System.currentTimeMillis() < until) continue;
                throw new IOException("No answer to the pairing request");
            }
            String type = reply.optString("type");
            if ("registered".equals(type)) {
                String k = reply.optJSONObject("payload") != null ? reply.getJSONObject("payload").optString("client-key") : "";
                if (!k.isEmpty() && !k.equals(key)) listener.keyChanged(k);
                ws.setTimeout(8000);
                return;
            }
            if ("error".equals(type)) throw new IOException("Pairing failed: " + reply.optString("error"));
            JSONObject p = reply.optJSONObject("payload");
            if (p != null && "PROMPT".equals(p.optString("pairingType"))) {
                listener.note("Accept the connection request on the TV with your remote…");
                ws.setTimeout(3000);
            }
        }
    }

    synchronized JSONObject call(String uri, JSONObject payload) throws Exception {
        String id = "req" + (++count);
        ws.send(new JSONObject().put("type", "request").put("id", id).put("uri", "ssap://" + uri)
            .put("payload", payload == null ? new JSONObject() : payload).toString());
        while (true) {
            JSONObject reply = new JSONObject(ws.recv());
            if (!id.equals(reply.optString("id"))) continue;
            JSONObject body = reply.optJSONObject("payload");
            if (body == null) body = new JSONObject();
            if ("error".equals(reply.optString("type")) || (body.has("returnValue") && !body.optBoolean("returnValue"))) {
                String why = reply.optString("error", body.optString("errorText", "error"));
                throw new IOException("TV error: " + why);
            }
            return body;
        }
    }

    synchronized void key(String name) throws Exception {
        if (pointer == null) {
            String path = call("com.webos.service.networkinput/getPointerInputSocket", null).getString("socketPath");
            pointer = new Ws(path, 6000);
        }
        try {
            pointer.send("type:button\nname:" + name.toUpperCase() + "\n\n");
        } catch (IOException e) {
            pointer.close();
            pointer = null;
            throw e;
        }
    }

    void close() {
        ws.close();
        if (pointer != null) pointer.close();
    }

    /** Wake-on-LAN: 6×FF then the MAC address 16 times, to the local broadcast address, 3 times. */
    static void wake(String ip, String mac) throws Exception {
        String hex = mac.replaceAll("[^0-9A-Fa-f]", "");
        if (hex.length() != 12) throw new IOException("Set the TV's MAC address first");
        byte[] bytes = new byte[6];
        for (int i = 0; i < 6; i++) bytes[i] = (byte) Integer.parseInt(hex.substring(i * 2, i * 2 + 2), 16);
        byte[] packet = new byte[6 + 16 * 6];
        for (int i = 0; i < 6; i++) packet[i] = (byte) 0xff;
        for (int i = 0; i < 16; i++) System.arraycopy(bytes, 0, packet, 6 + i * 6, 6);
        List<String> targets = new ArrayList<>();
        int dot = ip.lastIndexOf('.');
        if (dot > 0) targets.add(ip.substring(0, dot) + ".255");
        targets.add("255.255.255.255");
        try (DatagramSocket s = new DatagramSocket()) {
            s.setBroadcast(true);
            for (int k = 0; k < 3; k++)
                for (String t : targets) s.send(new DatagramPacket(packet, packet.length, InetAddress.getByName(t), 9));
        }
    }

    /** Looks for LG webOS TVs on the Wi-Fi (SSDP search for the second-screen service), ~3 s. */
    static List<String> find() throws IOException {
        String search = "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\n"
            + "ST: urn:lge-com:service:webos-second-screen:1\r\n\r\n";
        Set<String> found = new LinkedHashSet<>();
        try (DatagramSocket s = new DatagramSocket()) {
            s.setSoTimeout(700);
            byte[] data = search.getBytes(StandardCharsets.US_ASCII);
            InetAddress group = InetAddress.getByName("239.255.255.250");
            long end = System.currentTimeMillis() + 3200;
            int sent = 0;
            while (System.currentTimeMillis() < end) {
                if (sent < 3) { s.send(new DatagramPacket(data, data.length, group, 1900)); sent++; }
                byte[] buf = new byte[2048];
                DatagramPacket p = new DatagramPacket(buf, buf.length);
                try {
                    s.receive(p);
                    String text = new String(p.getData(), 0, p.getLength(), StandardCharsets.UTF_8).toLowerCase();
                    if (text.contains("webos") || text.contains("lge")) found.add(p.getAddress().getHostAddress());
                } catch (SocketTimeoutException ignored) { }
            }
        }
        return new ArrayList<>(found);
    }
}
