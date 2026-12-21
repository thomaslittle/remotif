import unittest,tempfile,json,wave,io
from pathlib import Path
import author
class AuthorTests(unittest.TestCase):
 def test_current_recipe_is_inert_and_preserves_fields(self):
  r=author.build({'engine':'remotif','recipe':{'wave':'noise','ms':1400,'bright':.1,'layers':[{'wave':'sine','pitch':60,'gain':.1}]}})
  self.assertEqual(r['kind'],'recipe');self.assertEqual(r['recipe']['ms'],1400);self.assertNotIn('file',r)
 def test_rejects_unknown_fields_paths_and_unbounded_requests(self):
  for req in [{'engine':'earshot','sound':'../../models'}, {'engine':'earshot','sound':'thunder','duration_ms':3001},{'engine':'earshot','sound':'thunder','seed':True},{'engine':'remotif','recipe':{'wave':'noise','ms':float('nan')}},{'engine':'remotif','recipe':{'file':'/etc/passwd'}},{'engine':'remotif','recipe':{'layers':[{}]*7}},{'engine':'earshot','sound':'thunder','model':'x'}]:
   with self.subTest(req=req),self.assertRaises(ValueError):author.validate(req)
 def test_thunder_writes_canonical_audio_and_is_deterministic(self):
  with tempfile.TemporaryDirectory() as d:
   req={'engine':'earshot','sound':'thunder','duration_ms':1644,'seed':94}
   a=author.build(req,d);b=author.build(req,d)
   self.assertEqual(a['file'],b['file']);self.assertEqual(a['sha256'],b['sha256']);self.assertEqual(a['recipe'],{'file':a['file'],'gain':1.0})
   with wave.open(str(Path(d)/a['file']),'rb') as w:
    self.assertEqual((w.getframerate(),w.getnchannels(),w.getsampwidth()),(44100,1,2));self.assertLessEqual(w.getnframes()/44100,3)
   self.assertLess((Path(d)/a['file']).stat().st_size,512*1024)
   self.assertFalse(a['models_used']);self.assertEqual(a['earshot_version'],'0.4.0')
if __name__=='__main__':unittest.main()
