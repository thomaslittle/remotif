package com.gathin.tvhome.design.widgets;
import org.junit.Test;
import static org.junit.Assert.*;

public class NasaMoonTest {
    @Test public void validatesDialAMoonReadingsAndDropsOutOfRangeValues() {
        double[] values=new double[NasaMoon.READINGS];
        java.util.Arrays.fill(values,Double.NaN);
        values[NasaMoon.PHASE]=85.09;values[NasaMoon.OBSCURATION]=0;values[NasaMoon.AGE]=18.84;
        values[NasaMoon.DIAMETER]=1965.1;values[NasaMoon.DISTANCE]=364728;values[NasaMoon.RA]=5.3269;
        values[NasaMoon.DEC]=27.7196;values[NasaMoon.SUBSOLAR_LON]=-44.47;values[NasaMoon.SUBSOLAR_LAT]=-1.434;
        values[NasaMoon.SUBEARTH_LON]=0.838;values[NasaMoon.SUBEARTH_LAT]=-5.972;values[NasaMoon.POSANGLE]=355.344;
        NasaMoon.Frame ok=NasaMoon.of(0,1,values,null,"fresh");
        assertEquals(85.09,ok.phase(),1e-9);assertEquals(364728,ok.distance(),1e-9);assertEquals(355.344,ok.posAngle(),1e-9);
        values[NasaMoon.PHASE]=120;values[NasaMoon.DISTANCE]=1;values[NasaMoon.DEC]=-120;values[NasaMoon.POSANGLE]=-3;
        NasaMoon.Frame bad=NasaMoon.of(0,1,values,null,"fresh");
        assertTrue(Double.isNaN(bad.phase()));assertTrue(Double.isNaN(bad.distance()));
        assertTrue(Double.isNaN(bad.dec()));assertTrue(Double.isNaN(bad.posAngle()));
    }
    @Test public void fallbackFrameCarriesNoInventedReadings() {
        NasaMoon.Frame f=NasaMoon.fallback(0,5);
        assertNull(f.image);assertEquals("fallback",f.state);
        for(int i=0;i<NasaMoon.READINGS;i++) assertTrue(Double.isNaN(f.readings[i]));
    }
    @Test public void permitsOnlyNasaUnlabelledFramesAndUpgradesHttps() throws Exception {
        String path="/vis/a000000/a005500/a005587/frames/730x730_1x1_30p/moon.7230.jpg";
        assertEquals("https://svs.gsfc.nasa.gov"+path,NasaMoon.imageUrl("http://svs.gsfc.nasa.gov"+path));
        for(String url:new String[]{"https://evil.example"+path,"https://svs.gsfc.nasa.gov.evil.example"+path,"https://svs.gsfc.nasa.gov@evil.example"+path,"https://127.0.0.1"+path,"https://svs.gsfc.nasa.gov"+path+"?x=1","https://svs.gsfc.nasa.gov/vis/a1/a2/a3/frames/fancy/comp.1.tif"}) {
            try { NasaMoon.imageUrl(url); fail(url); } catch(java.io.IOException expected) { }
        }
    }
    @Test public void guardedSocketRefusesPrivateAndUnresolvedTargets() throws Exception {
        Class<?> type=Class.forName("com.gathin.tvhome.design.widgets.NasaMoon$CheckedFactory$GuardedSocket");
        java.lang.reflect.Constructor<?> constructor=type.getDeclaredConstructor();constructor.setAccessible(true);
        for(java.net.SocketAddress target:new java.net.SocketAddress[]{new java.net.InetSocketAddress("127.0.0.1",443),java.net.InetSocketAddress.createUnresolved("localhost",443)}) {
            try(java.net.Socket socket=(java.net.Socket)constructor.newInstance()) {
                try {socket.connect(target,100);fail("Private or unresolved peer accepted");} catch(java.io.IOException expected) { }
            }
        }
    }
    @Test public void rejectsPrivateAndSpecialAddresses() throws Exception {
        java.lang.reflect.Method m;
        try { m=NasaMoon.class.getDeclaredMethod("publicAddress",java.net.InetAddress.class); }
        catch(NoSuchMethodException e) { fail("NASA source must validate resolved IP addresses");return; }
        m.setAccessible(true);
        for(String ip:new String[]{"127.0.0.1","10.0.0.1","172.16.0.1","192.168.1.1","169.254.1.1","100.64.0.1","::1","fc00::1","fe80::1"})
            assertEquals(ip,false,m.invoke(null,java.net.InetAddress.getByName(ip)));
        assertEquals(true,m.invoke(null,java.net.InetAddress.getByName("8.8.8.8")));
    }
}
