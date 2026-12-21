package com.gathin.tvhome.core.feed;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;
import java.nio.file.Path;
import java.util.concurrent.atomic.AtomicLong;
import static org.junit.jupiter.api.Assertions.*;
class FeedDiskTest {
 @TempDir Path dir;
 @Test void offlineRestartRetainsBodyAndRealCheckedTime() {
  AtomicLong now=new AtomicLong(1000);
  var disk=new FeedDisk(dir.toFile(),(url,tag)->new FeedDisk.Reply("good".getBytes(),false,"tag"),now::get);
  assertEquals("good",disk.refresh("https://example.test/a","same",b->b.equals("good")).body);
  now.set(100000);var offline=new FeedDisk(dir.toFile(),(u,t)->null,now::get);
  var s=offline.refresh("https://example.test/a","same",b->true);assertEquals("good",s.body);assertEquals(1000,s.checkedAt);assertEquals("stale",s.state(now.get(),90000));assertNotNull(s.error);
 }
 @Test void malformedResponseCannotOverwriteKnownGoodDiskSnapshot() {
  AtomicLong now=new AtomicLong(1000);var disk=new FeedDisk(dir.toFile(),(u,t)->new FeedDisk.Reply((t==null?"good":"bad").getBytes(),false,"tag"),now::get);
  disk.refresh("https://example.test/a","key",b->b.equals("good"));now.set(91000);
  assertNotNull(disk.refresh("https://example.test/a","key",b->b.equals("good")).error);
  assertEquals("good",disk.read("https://example.test/a","key").body);assertEquals(1000,disk.read("https://example.test/a","key").checkedAt);
 }
 @Test void conditionalNotModifiedAdvancesValidationWithoutReplacingBody() {
  AtomicLong now=new AtomicLong(1000);var disk=new FeedDisk(dir.toFile(),(u,t)->t==null?new FeedDisk.Reply("good".getBytes(),false,"tag"):new FeedDisk.Reply(null,true,"tag"),now::get);
  disk.refresh("https://example.test/a","key",b->true);now.set(91000);var s=disk.refresh("https://example.test/a","key",b->true);assertEquals("good",s.body);assertEquals(91000,s.checkedAt);assertNull(s.error);
 }
 @Test void reusingACacheKeyCannotLeakAnotherSourceOrAccountEvenOffline() {
  AtomicLong now=new AtomicLong(1000);var disk=new FeedDisk(dir.toFile(),(u,t)->new FeedDisk.Reply(u.getBytes(),false,null),now::get);
  disk.refresh("https://example.test/users/a","same",b->true);disk.refresh("https://example.test/users/b","same",b->true);
  var offline=new FeedDisk(dir.toFile(),(u,t)->null,now::get);
  assertEquals("https://example.test/users/a",offline.read("https://example.test/users/a","same").body);assertEquals("https://example.test/users/b",offline.read("https://example.test/users/b","same").body);assertNull(offline.read("https://example.test/users/c","same").body);
 }
 @Test void simultaneousSurfacesRevalidateOnceWithinTheirRefreshInterval() throws Exception {
  var requests=new java.util.concurrent.atomic.AtomicInteger();
  var disk=new FeedDisk(dir.toFile(),(u,t)->{requests.incrementAndGet();return new FeedDisk.Reply("good".getBytes(),false,"tag");},()->1000L);
  var pool=java.util.concurrent.Executors.newFixedThreadPool(2);
  try {
   var a=pool.submit(()->disk.refresh("https://example.test/a","one",b->true,90000));
   var b=pool.submit(()->disk.refresh("https://example.test/a","two",v->true,90000));
   assertEquals("good",a.get().body);assertEquals("good",b.get().body);assertEquals(1,requests.get());
  }finally{pool.shutdownNow();}
 }
 @Test void invalidFreshCacheIsRevalidatedWithoutSendingItsEtag() {
  var first=new FeedDisk(dir.toFile(),(u,t)->new FeedDisk.Reply("broken".getBytes(),false,"bad-tag"),()->1000L);
  first.refresh("https://example.test/a","key",b->true);
  var next=new FeedDisk(dir.toFile(),(u,t)->{assertNull(t);return new FeedDisk.Reply("valid".getBytes(),false,"good-tag");},()->2000L);
  assertEquals("valid",next.refresh("https://example.test/a","key",b->b.equals("valid"),90000).body);
 }
}
