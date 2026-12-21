package com.gathin.tvhome.design.widgets;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import org.json.JSONObject;
import java.io.*;
import java.net.HttpURLConnection;
import java.net.URI;
import java.net.InetAddress;
import java.net.URL;
import java.net.Proxy;
import java.net.Socket;
import java.net.SocketAddress;
import java.net.InetSocketAddress;
import javax.net.ssl.HttpsURLConnection;
import javax.net.ssl.SSLSocketFactory;
import java.nio.charset.StandardCharsets;
import java.time.Instant;
import java.time.LocalDateTime;
import java.time.ZoneOffset;
import java.time.format.DateTimeFormatter;
import java.util.Locale;

/**
 * Shared hourly NASA SVS Dial-A-Moon model frame: the phase image plus the model's own numbers
 * (illumination, obscuration, age, distance, apparent diameter, J2000 RA/Dec, sub-solar and
 * sub-Earth libration, bright-limb position angle). One memory frame and one disk file serve both
 * the widget and the detail window. Blocking: call only from an IO executor.
 */
final class NasaMoon {
    private static final long HOUR = 3_600_000L, RETRY = 300_000L;
    private static final int MAX_JSON = 64 * 1024, MAX_IMAGE = 3 * 1024 * 1024;
    private static final DateTimeFormatter TIME = DateTimeFormatter.ofPattern("yyyy-MM-dd'T'HH:mm", Locale.US);
    /** Reading order shared by the JSON parse, the memory frame and the v2 disk cache. */
    static final int PHASE = 0, OBSCURATION = 1, AGE = 2, DIAMETER = 3, DISTANCE = 4, RA = 5, DEC = 6,
            SUBSOLAR_LON = 7, SUBSOLAR_LAT = 8, SUBEARTH_LON = 9, SUBEARTH_LAT = 10, POSANGLE = 11;
    static final int READINGS = 12;
    /** Accepted ranges for each reading; anything outside, or missing, is stored as NaN. */
    private static final double[][] RANGES = {
            {0, 100}, {0, 100}, {0, 40}, {1500, 2500}, {300_000, 450_000}, {0, 24}, {-90, 90},
            {-180, 180}, {-90, 90}, {-180, 180}, {-90, 90}, {0, 360}};
    private static Frame frame;
    private static long lastAttemptHour = -1, lastAttemptAt;
    private static boolean diskRead;

    /** One validated frame. Readings the model did not report are NaN; {@code image} may be null. */
    static final class Frame {
        final long time, checkedAt;
        final double[] readings;
        final Bitmap image;
        /** fresh | cached | stale | fallback */
        final String state;

        private Frame(long time, long checkedAt, double[] readings, Bitmap image, String state) {
            this.time = time;
            this.checkedAt = checkedAt;
            this.readings = readings;
            this.image = image;
            this.state = state;
        }

        double phase() { return readings[PHASE]; }
        double obscuration() { return readings[OBSCURATION]; }
        double age() { return readings[AGE]; }
        double diameter() { return readings[DIAMETER]; }
        double distance() { return readings[DISTANCE]; }
        double ra() { return readings[RA]; }
        double dec() { return readings[DEC]; }
        double subsolarLon() { return readings[SUBSOLAR_LON]; }
        double subsolarLat() { return readings[SUBSOLAR_LAT]; }
        double subearthLon() { return readings[SUBEARTH_LON]; }
        double subearthLat() { return readings[SUBEARTH_LAT]; }
        double posAngle() { return readings[POSANGLE]; }

        Frame withState(String state) {
            return new Frame(time, checkedAt, readings, image, state);
        }
    }

    /** Validates each reading once, so the widget, the cache and the detail all share one rule. */
    static Frame of(long time, long checkedAt, double[] values, Bitmap image, String state) {
        if (values == null || values.length != READINGS) throw new IllegalArgumentException("readings");
        double[] clean = new double[READINGS];
        for (int i = 0; i < READINGS; i++) {
            double v = values[i];
            clean[i] = Double.isFinite(v) && v >= RANGES[i][0] && v <= RANGES[i][1] ? v : Double.NaN;
        }
        return new Frame(time, checkedAt, clean, image, state);
    }

    static synchronized Frame get(Context context, long now) {
        long hour = Math.floorDiv(now, HOUR) * HOUR;
        File file = new File(context.getCacheDir(), "nasa-dial-a-moon-v2.bin");
        if (!diskRead) {
            diskRead = true;
            frame = read(file);
        }
        if (frame != null && frame.time == hour && frame.image != null) {
            return "fresh".equals(frame.state) ? frame : frame.withState("cached");
        }
        if (lastAttemptHour == hour && now - lastAttemptAt < RETRY && now >= lastAttemptAt) {
            if (frame != null && frame.time == hour && "fallback".equals(frame.state)) return frame;
            return frame != null && frame.image != null ? frame.withState("stale") : fallback(hour, lastAttemptAt);
        }
        lastAttemptHour = hour;
        lastAttemptAt = now;
        try {
            String stamp = TIME.format(LocalDateTime.ofInstant(Instant.ofEpochMilli(hour), ZoneOffset.UTC));
            JSONObject json = new JSONObject(new String(download("https://svs.gsfc.nasa.gov/api/dialamoon/" + stamp, MAX_JSON), StandardCharsets.UTF_8));
            long responseTime = LocalDateTime.parse(json.getString("time"), TIME).toInstant(ZoneOffset.UTC).toEpochMilli();
            if (responseTime != hour) throw new IOException("Unexpected NASA frame time");
            double[] values = new double[READINGS];
            values[PHASE] = json.optDouble("phase", Double.NaN);
            values[OBSCURATION] = json.optDouble("obscuration", Double.NaN);
            values[AGE] = json.optDouble("age", Double.NaN);
            values[DIAMETER] = json.optDouble("diameter", Double.NaN);
            values[DISTANCE] = json.optDouble("distance", Double.NaN);
            values[RA] = json.optDouble("j2000_ra", Double.NaN);
            values[DEC] = json.optDouble("j2000_dec", Double.NaN);
            values[SUBSOLAR_LON] = json.optDouble("subsolar_lon", Double.NaN);
            values[SUBSOLAR_LAT] = json.optDouble("subsolar_lat", Double.NaN);
            values[SUBEARTH_LON] = json.optDouble("subearth_lon", Double.NaN);
            values[SUBEARTH_LAT] = json.optDouble("subearth_lat", Double.NaN);
            values[POSANGLE] = json.optDouble("posangle", Double.NaN);
            if (!Double.isFinite(values[PHASE])) throw new IOException("Invalid NASA illumination");
            String imageUrl = imageUrl(json.getJSONObject("image").getString("url"));
            byte[] bytes = download(imageUrl, MAX_IMAGE);
            Bitmap image = decode(bytes);
            if (image == null) throw new IOException("Invalid moon image");
            Frame next = of(hour, now, values, image, "fresh");
            frame = next;
            save(file, next, bytes);
            return next;
        } catch (Exception e) {
            android.util.Log.w("NasaMoon", "NASA model unavailable: " + e.getClass().getSimpleName());
            return frame != null && frame.image != null ? frame.withState("stale") : fallback(hour, now);
        }
    }

    static Frame fallback(long hour, long checkedAt) {
        double[] none = new double[READINGS];
        java.util.Arrays.fill(none, Double.NaN);
        return of(hour, checkedAt, none, null, "fallback");
    }

    /** Only NASA's public SVS frame image path is permitted; no redirects or userinfo. */
    static String imageUrl(String raw) throws Exception {
        URI u = new URI(raw);
        String scheme=u.getScheme();
        if (!("http".equalsIgnoreCase(scheme) || "https".equalsIgnoreCase(scheme)) ||
            !"svs.gsfc.nasa.gov".equalsIgnoreCase(u.getHost()) || u.getUserInfo()!=null || u.getPort()!=-1 ||
            u.getRawQuery()!=null || u.getRawFragment()!=null || u.getRawPath()==null ||
            !u.getRawPath().matches("/vis/a[0-9]+/a[0-9]+/a[0-9]+/frames/730x730_1x1_30p/moon\\.[0-9]+\\.jpg"))
            throw new IOException("Untrusted NASA image URL");
        return "https://svs.gsfc.nasa.gov"+u.getRawPath();
    }
    private static byte[] download(String url, int limit) throws Exception {
        URL target = new URL(url);
        if (!"https".equals(target.getProtocol()) || !"svs.gsfc.nasa.gov".equals(target.getHost()) || target.getUserInfo()!=null || target.getPort()!=-1 || target.getQuery()!=null || target.getRef()!=null)
            throw new IOException("Untrusted NASA endpoint");
        String path=target.getPath();
        boolean api=path.matches("/api/dialamoon/[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}");
        boolean image=path.matches("/vis/a[0-9]+/a[0-9]+/a[0-9]+/frames/730x730_1x1_30p/moon\\.[0-9]+\\.jpg");
        if(!api && !image) throw new IOException("Untrusted NASA path");
        InetAddress[] addresses=InetAddress.getAllByName(target.getHost());
        if(addresses.length==0) throw new IOException("NASA host did not resolve");
        for(InetAddress address:addresses) if(!publicAddress(address)) throw new IOException("NASA host resolved to a non-public address");
        HttpsURLConnection c=(HttpsURLConnection)target.openConnection(Proxy.NO_PROXY);
        c.setSSLSocketFactory(new CheckedFactory((SSLSocketFactory)SSLSocketFactory.getDefault(), "svs.gsfc.nasa.gov"));
        c.setInstanceFollowRedirects(false); c.setConnectTimeout(6000); c.setReadTimeout(6000);
        c.setRequestProperty("User-Agent", "Remotif/5 (TV launcher)");
        try {
            if (c.getResponseCode()!=200 || c.getContentLengthLong()>limit) throw new IOException("NASA HTTP error");
            String type=c.getContentType();
            if(type==null || !type.toLowerCase(Locale.ROOT).split(";",2)[0].trim().equals(api?"application/json":"image/jpeg"))
                throw new IOException("Unexpected NASA content type");
            try (InputStream in=c.getInputStream(); ByteArrayOutputStream out=new ByteArrayOutputStream()) {
                byte[] b=new byte[8192]; int n, total=0;
                while ((n=in.read(b))!=-1) { total+=n; if(total>limit) throw new IOException("NASA response too large"); out.write(b,0,n); }
                return out.toByteArray();
            }
        } finally { c.disconnect(); }
    }
    /** Rechecks the actual connected peer before TLS/HTTP, closing DNS-rebinding gaps. */
    static final class CheckedFactory extends SSLSocketFactory {
        private final SSLSocketFactory delegate; private final String expectedHost;
        CheckedFactory(SSLSocketFactory d,String expectedHost){delegate=d;this.expectedHost=expectedHost;}
        @Override public String[] getDefaultCipherSuites(){return delegate.getDefaultCipherSuites();}
        @Override public String[] getSupportedCipherSuites(){return delegate.getSupportedCipherSuites();}
        private Socket checked(Socket s) throws IOException {
            InetAddress peer=s.getInetAddress();
            if(peer==null || !publicAddress(peer)){try{s.close();}catch(IOException ignored){} throw new IOException("Non-public NASA connection");}
            return s;
        }
        private void host(String host) throws IOException {if(!expectedHost.equalsIgnoreCase(host))throw new IOException("Untrusted TLS host");}
        @Override public Socket createSocket() {return new GuardedSocket();}
        private static final class GuardedSocket extends Socket {
            @Override public void connect(SocketAddress endpoint,int timeout) throws IOException {
                if(!(endpoint instanceof InetSocketAddress)) throw new IOException("Untrusted socket endpoint");
                InetSocketAddress target=(InetSocketAddress)endpoint;
                if(target.getPort()!=443) throw new IOException("Untrusted socket port");
                InetAddress peer=target.getAddress();
                if(peer==null || !publicAddress(peer))throw new IOException("Non-public socket endpoint");
                super.connect(new InetSocketAddress(peer,target.getPort()),timeout);
                if(!publicAddress(getInetAddress())){close();throw new IOException("Non-public connected peer");}
            }
            @Override public void connect(SocketAddress endpoint) throws IOException {connect(endpoint,6000);}
        }
        @Override public Socket createSocket(Socket socket,String hostname,int port,boolean close) throws IOException {
            host(hostname);if(port!=443)throw new IOException("Untrusted TLS port");checked(socket);return checked(delegate.createSocket(socket,hostname,port,close));
        }
        @Override public Socket createSocket(String hostname,int port) throws IOException {
            host(hostname);if(port!=443)throw new IOException("Untrusted TLS port");return checked(delegate.createSocket(hostname,port));
        }
        @Override public Socket createSocket(String hostname,int port,InetAddress local,int localPort) throws IOException {
            host(hostname);if(port!=443)throw new IOException("Untrusted TLS port");return checked(delegate.createSocket(hostname,port,local,localPort));
        }
        @Override public Socket createSocket(InetAddress address,int port) throws IOException {throw new IOException("TLS hostname required");}
        @Override public Socket createSocket(InetAddress address,int port,InetAddress local,int localPort) throws IOException {throw new IOException("TLS hostname required");}
    }
    /** Reject local, private, multicast, shared and documentation-only ranges. */
    static boolean publicAddress(InetAddress address) {
        if(address.isAnyLocalAddress() || address.isLoopbackAddress() || address.isLinkLocalAddress() || address.isSiteLocalAddress() || address.isMulticastAddress()) return false;
        byte[] b=address.getAddress();
        if(b.length==4) {
            int a=b[0]&255, c=b[1]&255, d=b[2]&255;
            return !(a==0 || a==10 || a==127 || a>=224 || (a==100 && c>=64 && c<=127) ||
                (a==169 && c==254) || (a==172 && c>=16 && c<=31) || (a==192 && c==168) ||
                (a==192 && c==0 && (d==0 || d==2)) || (a==198 && (c==18 || c==19 || (c==51 && d==100))) ||
                (a==203 && c==0 && d==113));
        }
        if(b.length!=16 || (b[0]&0xfe)==0xfc || ((b[0]&255)==0x20 && (b[1]&255)==0x01 && (b[2]&255)==0x0d && (b[3]&255)==0xb8)) return false;
        return true;
    }
    private static Bitmap decode(byte[] bytes) {
        BitmapFactory.Options o=new BitmapFactory.Options(); o.inJustDecodeBounds=true;
        BitmapFactory.decodeByteArray(bytes,0,bytes.length,o);
        if(o.outWidth!=730 || o.outHeight!=730 || !"image/jpeg".equals(o.outMimeType)) return null;
        return BitmapFactory.decodeByteArray(bytes,0,bytes.length);
    }
    private static Frame read(File file) {
        try (DataInputStream in=new DataInputStream(new FileInputStream(file))) {
            if(in.readInt()!=2) return null;
            long time=in.readLong(), checked=in.readLong();
            double[] values=new double[READINGS];
            for(int i=0;i<READINGS;i++) values[i]=in.readDouble();
            int size=in.readInt();
            if(time<0 || time%HOUR!=0 || checked<0 || size<=0 || size>MAX_IMAGE) return null;
            byte[] bytes=new byte[size]; in.readFully(bytes); if(in.read()!=-1) return null;
            Bitmap bitmap=decode(bytes); return bitmap==null?null:of(time,checked,values,bitmap,"cached");
        } catch(Exception e) { return null; }
    }
    private static void save(File file,Frame frame,byte[] bytes) {
        File tmp=new File(file.getPath()+".tmp");
        try (DataOutputStream out=new DataOutputStream(new FileOutputStream(tmp))) {
            out.writeInt(2);out.writeLong(frame.time);out.writeLong(frame.checkedAt);
            for(double v:frame.readings) out.writeDouble(v);
            out.writeInt(bytes.length);out.write(bytes);
            out.flush();
        } catch(Exception e) { tmp.delete();return; }
        if(!tmp.renameTo(file)) tmp.delete();
    }
}
