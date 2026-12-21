package com.gathin.tvhome.core.feed;
import org.junit.jupiter.api.Test;
import static org.junit.jupiter.api.Assertions.*;
class FeedStoreTest {
 @Test void homeAndDreamResumeTheSameLatestSuccessfulSource() {
  FeedStore store=new FeedStore();var home=store.feed("https://example.test/a");var dream=store.feed("https://example.test/a");
  assertSame(home,dream);assertTrue(home.begin(1000,90000));home.success("first",1000);
  assertFalse(dream.begin(2000,90000));assertTrue(dream.begin(91000,90000));dream.success("latest",91000);
  assertEquals("latest",home.snapshot().body);assertEquals(91000,home.snapshot().checkedAt);
 }
 @Test void failurePreservesKnownDataAndThrottlesResumeRetries() {
  var f=new FeedStore().feed("https://example.test/a");f.seed("cached",1000);assertTrue(f.begin(91000,90000));f.failure("offline",91000);
  var s=f.snapshot();assertEquals("cached",s.body);assertEquals(1000,s.checkedAt);assertEquals("stale",s.state(91001,90000));assertFalse(f.begin(92000,90000));assertTrue(f.begin(181000,90000));f.success("fresh",181000);assertEquals("fresh",f.snapshot().state(181001,90000));
 }
 @Test void unknownOrExpiredDataIsNeverPresentedAsFresh() {
  var f=new FeedStore().feed("https://example.test/a");assertEquals("unavailable",f.snapshot().state(1000,90000));f.failure("timeout",1000);assertEquals("unavailable",f.snapshot().state(1001,90000));f.seed("old",500);assertEquals("stale",f.snapshot().state(1001,90000));
 }
 @Test void onlyOneFlightAndNoOldDiskSeedCanReplaceANewerSnapshot() {
  var f=new FeedStore().feed("https://example.test/a");assertTrue(f.begin(1000,90000));assertFalse(f.begin(1000,90000));f.success("new",1000);f.seed("old",100);assertEquals("new",f.snapshot().body);assertFalse(f.begin(1001,90000));
 }
 @Test void notModifiedRevalidatesTheBodyAndAccountUrlsStayIsolated() {
  FeedStore store=new FeedStore();var a=store.feed("https://example.test/users/a");a.seed("a",1000);assertTrue(a.begin(91000,90000));a.success(a.snapshot().body,91000);assertEquals("a",a.snapshot().body);assertEquals("fresh",a.snapshot().state(91001,90000));assertNull(store.feed("https://example.test/users/b").snapshot().body);
 }
 @Test void shorterSubscriberIntervalIsHonoredWithoutAnExtraParallelRequest() {
  var f=new FeedStore().feed("https://example.test/a");f.seed("a",1000);assertFalse(f.begin(1500,90000));assertTrue(f.begin(11000,10000));assertFalse(f.begin(11000,90000));f.success("b",11000);assertEquals(21000,f.nextAt(10000));
 }
 @Test void clockRollbackRevalidatesWithoutAnOfflineRetryLoop() {
  var f=new FeedStore().feed("https://example.test/a");f.seed("known",100000);
  assertTrue(f.begin(1000,90000));f.failure("offline",1000);
  assertEquals("known",f.snapshot().body);assertEquals("stale",f.snapshot().state(1001,90000));
  assertFalse(f.begin(1001,90000));assertTrue(f.begin(91000,90000));
 }
}
