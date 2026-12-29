"""Offline checks only. No validation outcome here is a live game pass."""
from dataclasses import replace
import re
from struct import unpack
import unittest

from generate import HERE, inventory, render, sources
from schema import require
from scenarios import (EVENTS, FULL, INITIAL, RETRY, START, check_isolation, checked, inputs, owners,
                       refine, same, serial)

SKIP = {
    'debris.Debris.earthworks',
    'structure.Structure.response_factor', 'structure.Structure.pulse_factor',
    'contact.Point.motor', 'contact.Point.soil_share', 'contact.Shape.gear_stop',
    'craft/catalog/spec.Spec.stageable', 'craft/catalog/spec.Spec.imported',
    'airframe.Airframe.canopy_trim', 'airframe.Stack.cone', 'airframe.Fins.targets',
    'panels.Panel.target', 'rotation.Attitude.targets_committed',
    'rotation.Attitude.gimbal_targets', 'rotation.Attitude.gimbal_sample',
    'rotation.Attitude.incident',
}


def coverage(parts):
    # Parse the reviewed inventory separately from the generator's source walk.
    expected, actual, skipped = [], [], set()
    types, aliases, variants = set(), set(), 0
    for row in (HERE/'fields.tsv').read_text().splitlines()[1:]:
        key, kind, variant, fields = row.split('\t')
        if kind == 'type':
            aliases.add(key)
            continue
        types.add(key)
        mod, ty = key.split('.')
        body = parts['append/src/'+mod+'.rs']
        head = 'impl crate::restore::Exact for '+ty+' {'
        require(body.count(head) == 1, key)
        block = body.split(head)[1].split('\n}')[0]
        require('..' not in block and '_ =>' not in block, key)
        tag = key
        if kind == 'enum':
            tag += '::'+variant
            variants += 1
            require(f'panic!("{tag} variant")' in block, tag)
        if fields == '-':
            continue
        for i, item in enumerate(fields.split(' | ')):
            field, ty = item.split(': ', 1)
            name = tag+'.'+field
            if ty.startswith('!'):
                skipped.add(name)
            expected.append(name)
            require(f'{field}: x{i}' in block and f'{field}: y{i}' in block, name)
            require(f'c.child("{name}", {i}, x{i}, y{i});' in block, name)
    for body in parts.values():
        actual.extend(re.findall(r'c\.child\("([^"]+)", \d+, x\d+, y\d+\);', body))
    require(sorted(expected)==sorted(actual), 'coverage')
    require(skipped==SKIP and len(skipped)==16, 'skips')
    require(aliases=={'tree_solve.Row','craft/transform.V','thermal.Zones'}, 'aliases')
    require((len(types), len(expected), variants)==(135, 732, 134), 'inventory')


class Static(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.src = sources()
        cls.parts = render(cls.src)

    def test_coverage(self):
        coverage(self.parts)
        self.assertEqual(len(self.parts['envelope.tsv'].splitlines()), 61)
        self.assertEqual(self.parts['envelope.tsv'].count('OPEN'), 58)
        self.assertEqual(self.parts, render(self.src))
        other = self.parts['obligations.tsv'].splitlines()[1:]
        ws = [row.split('\t') for row in other if row.startswith('intercraft.Workspace\t')]
        self.assertEqual(len(ws), 28)
        self.assertEqual([name for _,name,_,check in ws if check=='OPEN (test only)'],
                         ['first_push', 'stage_balance'])
        self.assertEqual(sum(check=='OPEN' for _,_,_,check in ws), 26)
        self.assertEqual(sum('test only' in row for row in other), 2)
        self.assertTrue(all('OPEN' in row for row in other))
        self.assertIn('companion.Companion\tcoast_copy', self.parts['obligations.tsv'])
        self.assertIn('self.starts.clear();', self.src['intercraft'].split('impl Clone for Workspace')[1][:400])
        for k, text in self.parts.items():
            if k.endswith('.rs'):
                self.assertIn('UNCOMPILED', text)
                self.assertNotRegex(text, r'unsafe|serde|Debug|transmute|get_or_init|gear_stop\(')
        self.assertIn('match (self.get(), b.get())', self.parts['new/src/restore.rs'])
        self.assertIn('saved.stacks.as_ptr() == Arc::as_ptr(stacks)', self.src['transient'])
        self.assertIn('while arc.time < target', self.src['debris'])
        self.assertIn('pieces[extra.clone()].clone_from_slice(&original[extra])',
                      self.src['debris_parallel'])
        self.assertIn('trial.probe_floor(world, &self.participants)?', self.src['intercraft'])
        self.assertIn('trial.piece(world.trial_id(trial, id)).ground_onset() == time',
                      self.src['intercraft'])
        self.assertIn('for _ in 0..12 {', self.src['intercraft'].split('fn refine_ground(')[1][:500])

    def test_skipped_or_miswired_field(self):
        for key, text in self.parts.items():
            calls = re.findall(r'c\.child\("([^"]+)", (\d+), x\d+, y\d+\);', text)
            for name, i in calls:
                if name in SKIP:
                    call = f'c.child("{name}", {i}, x{i}, y{i});'
                    bad = dict(self.parts, **{key:text.replace(call, '')})
                    with self.assertRaises(ValueError):
                        coverage(bad)
        k = 'append/src/debris.rs'
        bad = self.parts.copy()
        bad[k] = bad[k].replace('"debris.Debris.pos", 0, x0, y0', '"debris.Debris.pos", 0, x0, y1')
        with self.assertRaises(ValueError):
            coverage(bad)

    def test_source_drift(self):
        bad = self.src.copy()
        bad['debris'] = bad['debris'].replace('pub struct Debris {',
                                             'pub struct Debris {\n    new_cache: f64,')
        self.assertNotEqual(inventory(bad), inventory(self.src))
        with self.assertRaisesRegex(ValueError, 'source drift'):
            render(bad)
        bad = self.src.copy()
        bad['intercraft'] += '\n'
        with self.assertRaisesRegex(ValueError, 'source drift'):
            render(bad)

    def test_private_reference(self):
        serial_code = (HERE/'serial.rs').read_text()
        self.assertNotRegex(serial_code, r'parallel::|probe_floor\(|\.advance\(|visibility::')
        self.assertIn('in (0..self.debris.len()).rev()', serial_code)
        self.assertIn('world.companions.len() + 1 + slot', serial_code)
        self.assertIn('d.step_piece(end, &self.terrain, None, limit)', serial_code)
        self.assertIn('Err(d.time - world.time)', serial_code)
        self.assertIn('Ok(Some(d.time))', serial_code)
        ref = (HERE/'refine.rs').read_text()
        self.assertNotRegex(ref, r'trial_id\(|\.refine_ground\(|\.piece\(')
        self.assertIn('1 + trial.companions.len() + slot', ref)
        self.assertIn('for pass in 0..12', ref)
        self.assertIn('probe.step_to(t, &world.terrain)', ref)
        self.assertIn('let mut t = world.time + duration', ref)


class Fixtures(unittest.TestCase):
    def reject(self, a, b):
        with self.assertRaises(ValueError):
            same(a, b)

    def test_value_failures(self):
        a = INITIAL[0]
        self.reject(a, replace(a, targets=(-0.0,)))
        self.reject(a, replace(a, marks=a.marks[::-1]))
        self.reject(a, replace(a, marks=(('Trough', 0.0), a.marks[1])))
        self.reject(INITIAL, INITIAL[::-1])
        self.reject(INITIAL, INITIAL[1:])
        self.reject(False, 0)
        nan = [unpack('>d', bytes.fromhex('7ff800000000000'+n))[0] for n in ('1', '2')]
        same(nan[0], nan[0])
        self.reject(*nan)

    def test_cache_owner(self):
        a, b, x, y = [1], [1], [1], [1]
        good = owners((a, b), (a, b))
        same(good, owners((x, y), (x, y)))
        self.reject(good, owners((x, y), (y, y)))
        self.reject(good, owners((x, x), (x, x)))
        with self.assertRaises(ValueError):
            owners((a, b), (x,))

    def test_latch_isolation(self):
        a, b, x, y = [0.0], [0.0], [0.0], [0.0]
        check_isolation((a,a,b), (x,x,y))
        for copy in ((x,y,y), (x,x,a), (x,x,[]), (x,x,[-0.0])):
            with self.assertRaises(ValueError):
                check_isolation((a,a,b), copy)

    def test_complete_and_interrupted(self):
        for mode in ('full', 'paired', 'old', 'unpaired'):
            roster, winner, decision = checked(FULL if mode == 'full' else EVENTS, *inputs(mode))
            if mode == 'full':
                same((winner, decision), (None, ('Ok', None)))
                same(roster, inputs(mode)[0])
            else:
                same(winner, 4)
                same(roster[:4], INITIAL[:4])
                same(decision, ('Err', RETRY-START) if mode=='paired' else ('Ok', RETRY))

    def test_missing_restore_and_partial(self):
        for slot in (1, 2, 3):  # suppressed complete, suppressed stop, hidden real stop
            with self.assertRaises(ValueError):
                checked(EVENTS, *inputs('paired'), omit=slot)
        with self.assertRaises(ValueError):
            checked(EVENTS, *inputs('paired'), promote=True)
        unchanged = tuple(e for e in EVENTS if e[0]!='mark')
        checked(unchanged, *inputs('paired'))
        with self.assertRaises(ValueError):
            checked(unchanged, *inputs('paired'), omit=1)
        expected = serial(*inputs('paired'))[0]
        self.reject(expected, (replace(expected[0], time=RETRY),)+expected[1:])

    def test_bad_order(self):
        for events in (EVENTS[:7]+EVENTS[8:9]+EVENTS[7:8]+EVENTS[9:],
                       EVENTS[:-2]+EVENTS[-1:]+EVENTS[-2:-1],
                       EVENTS+(('report', 2),), EVENTS[:-2]+EVENTS[-1:],
                       EVENTS[1:2]+EVENTS[:1]+EVENTS[2:],
                       EVENTS[:8]+(('mark', 2, 1, 3),)+EVENTS[9:]):
            with self.assertRaises(ValueError):
                checked(events, *inputs('paired'))

    def test_time_and_reads(self):
        roster, winner, duration = serial(*inputs('paired'))
        self.reject(duration, ('Err', RETRY))
        self.reject(duration, ('Ok', RETRY-START))
        trace, returned = refine(roster, duration[1])
        same(tuple(e[1:3] for e in trace if e[0]=='read'), ((1, 3), (4, 6)))
        same(tuple(e[1] for e in trace if e[0]=='clone'), (0, 1))
        same(returned, (RETRY-1e-7)-START)
        for i in range(len(trace)):
            self.reject(trace, trace[:i]+trace[i+1:])
        self.reject(trace, tuple((e[0],e[1],e[2]+1,*e[3:]) if e[0]=='read' else e for e in trace))
        for dt in (0., 1., 0.5, RETRY):
            same(refine(roster, dt), ((), dt))
        short, dt = refine(roster, duration[1], pairs=((0, 4),))
        same(dt, duration[1])
        same(tuple(e[0] for e in short), ('visit', 'visit', 'read'))
        deep, dt = refine(roster, duration[1], next_onsets=tuple(RETRY-i*1e-8 for i in range(1,13)))
        same(sum(e[0]=='step' for e in deep), 12)
        same(dt, (RETRY-12*1e-8)-START)


if __name__ == '__main__':
    unittest.main(verbosity=2)
