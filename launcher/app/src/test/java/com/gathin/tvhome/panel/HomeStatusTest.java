package com.gathin.tvhome.panel;
import org.junit.Test;
import static org.junit.Assert.*;
public class HomeStatusTest {
 @Test public void sonySelectionDoesNotBecomeResolverFailure() {
  HomeStatus s=new HomeStatus("Remotif", "Google TV", true, true, false);
  assertEquals("Selected Home: Remotif",s.selection());
  assertEquals("Home selection saved: Remotif",s.receipt());
  assertEquals("Remotif (Home-button service)",s.routing());
  assertTrue(s.details().contains("Android resolver: Google TV"));
 }
 @Test public void unknownSelectionIsNotGuessedFromResolver() {
  HomeStatus s=new HomeStatus(null,"Google TV",false,false,false);
  assertEquals("Selected Home: Unknown",s.selection());
  assertEquals("Returned from Home settings · selection unavailable",s.receipt());
  assertEquals("Google TV (Android resolver)",s.routing());
 }
 @Test public void enabledButDisconnectedIsNotClaimedAsWorking() {
  HomeStatus s=new HomeStatus("Remotif","Google TV",true,false,false);
  assertEquals("Remotif service enabled · connection pending",s.routing());
 }
 @Test public void resolverWorksWithoutAccessibility() {
  HomeStatus s=new HomeStatus("Remotif","Remotif",false,false,true);
  assertEquals("Remotif (Android resolver)",s.routing());
 }
}
