package com.gathin.tvhome.design.widgets;
import org.junit.Test;
import static org.junit.Assert.*;
import java.lang.reflect.*;
public class GlmGateTest {
 @Test public void suppressesOldDuplicateAndCooldownEvents() throws Exception {
  Class<?> c;try{c=Class.forName("com.gathin.tvhome.design.widgets.GlmGate");}catch(ClassNotFoundException e){fail("event gate missing");return;}
  Constructor<?> k=c.getDeclaredConstructor(long.class);k.setAccessible(true);Object gate=k.newInstance(1_000_000L);
  Method m=c.getDeclaredMethod("accept",String.class,long.class,long.class,double.class,double.class,double.class,double.class);m.setAccessible(true);
  assertNull(m.invoke(gate,"before",999_000L,1_010_000L,40.,-90.,40.,-90.));
  assertNotNull(m.invoke(gate,"new",1_010_000L,1_011_000L,40.,-90.,40.,-90.));
  assertNull(m.invoke(gate,"new",1_010_000L,1_050_000L,40.,-90.,40.,-90.));
  assertNull(m.invoke(gate,"cooldown",1_012_000L,1_013_000L,40.,-90.,40.,-90.));
  assertNull(m.invoke(gate,"too-far",1_050_000L,1_051_000L,20.,-90.,40.,-90.));
 }
}
