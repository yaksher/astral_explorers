import unittest

from audit import timeline, transition
from capture import Piece, bed, clock, opening_seam, pair_minima


def fixture(source,y,owner='0',index='0'):
    fields = dict(x=0,y=y,z=0,ax=0,ay=1,az=0,radius=1,top=1,length=2,
                  source_id=source,part=source+'-Whole',index=index,owner=owner,end_s=.125)
    return Piece.parse(fields)


class Records(unittest.TestCase):
    def test_bed_is_local(self):
        p = fixture('2',1.5)
        p.row.update(gx=0,gy=.25,gz=0,nx=0,ny=1,nz=0,sx=0,sy=.5,sz=0,
                     body_radius_m=1737400)
        self.assertEqual(bed(p)[0],.25)
        p.row.update(gy=.625)
        self.assertEqual(bed(p)[0],-.125)

    def test_stressed_release_and_new_index(self):
        old = [fixture('0-0-0',0),fixture('0-1-0',1.6,index='7')]
        new = [old[0],fixture('0-1-0',1.6,owner='2')]
        initial = {p.source:'0' for p in old}
        self.assertIsNone(pair_minima(old,initial)['released'].depth())
        self.assertAlmostEqual(opening_seam(old,False).depth()[0],.4)
        self.assertAlmostEqual(pair_minima(new,initial)['released'].depth()[0],.4)
        sample = dict(t=.125,max_hi=0.,max_lo=0.)
        transition((sample,old),new)
        self.assertAlmostEqual(sample['precut'][0],.4)
        self.assertTrue(sample['precut'][2].endswith('0-1-0/0/7'))

    def test_unknown_source_and_shortened_probe(self):
        pp = [fixture('A',0),fixture('B',1.6,owner='1')]
        self.assertAlmostEqual(pair_minima(pp,{'A':'0'})['unknown'].depth()[0],.4)
        samples = [dict(k=0,t=0.,complete=True,stage='tick',max_hi=0.),
                   dict(k=1,t=1/60,complete=True,stage='target',requested=1/60,max_hi=0.),
                   dict(k=2,t=.03,complete=True,stage='tick',max_hi=0.)]
        observations = list(timeline('test',samples,0.,.03))
        self.assertEqual(observations[2]['status'],'unsampled')
        self.assertEqual(observations[2]['probe_s'],1/60)
        self.assertEqual(observations[4]['status'],'unreached')

    def test_early_return_preserves_clock(self):
        prior = dict(start_s=0,end_s=.001,requested_s=1/60)
        later = dict(start_s=1/60,end_s=2/60,requested_s=2/60)
        self.assertEqual(clock([prior]),.001)
        with self.assertRaises(ValueError):
            clock([prior,later])
