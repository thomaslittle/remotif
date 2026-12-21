package com.gathin.tvhome.design.widgets;
import org.junit.Test;
import static org.junit.Assert.*;
import java.lang.reflect.*;
import java.nio.file.*;
import java.util.*;

public class GlmDecoderTest {
 @Test public void readsActualNoaaFlashCoordinatesAndQuality() throws Exception {
   Class<?> type;
   try { type=Class.forName("com.gathin.tvhome.design.widgets.GlmDecoder"); }
   catch(ClassNotFoundException e){fail("GOES event decoder is missing");return;}
   Method read=type.getDeclaredMethod("decode",byte[].class);read.setAccessible(true);
   byte[] bytes=Files.readAllBytes(Path.of("src/test/resources/goes19-glm-sample.nc"));
   Object result=read.invoke(null,(Object)bytes);
   assertTrue(result instanceof List);
   List<?> flashes=(List<?>)result;
   assertEquals(110,flashes.size()); // 22 degraded-quality flashes are excluded.
   Object first=flashes.get(0);Field lat=first.getClass().getDeclaredField("latitude");lat.setAccessible(true);
   Field lon=first.getClass().getDeclaredField("longitude");lon.setAccessible(true);
   assertEquals(2.743258,lat.getDouble(first),.0001);assertEquals(-66.463554,lon.getDouble(first),.0001);
   assertNull("garbage must not read as a quiet frame",read.invoke(null,(Object)new byte[]{1,2,3}));
   assertNull("oversized input is refused",read.invoke(null,(Object)new byte[2*1024*1024+1]));
 }
}
