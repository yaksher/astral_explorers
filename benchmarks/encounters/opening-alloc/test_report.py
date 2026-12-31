"""Portable checks on selection, joins, ledger failures and net arithmetic."""
from collections import Counter, defaultdict
from copy import deepcopy
import unittest

import analyze as a
from report import passes, observed_digest


class Opening(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.control = a.ref_data()
        cls.case = "common-500"
        cls.key = "1", cls.case
        cls.data = {
            name:[{k:v for k,v in r.items() if k not in ("workers","case")}
                  for r in a.rows(a.HERE/"evidence"/"stock"/(name+".csv.xz"))
                  if (r["workers"],r["case"])==cls.key]
            for name in ("calls","sites","attempts","retained")
        }

    def reduce(self,d):
        result = defaultdict(list)
        a.groups(d,*self.key,d["calls"],self.control[self.key],result,defaultdict(Counter))
        return result

    def test_saved_windows_and_inclusive_ties(self):
        for w in a.WORKERS:
            for case in a.CASES:
                selected = a.selections(case,w,self.control[w,case])
                self.assertEqual(selected["peak"],selected["inclusive"])
                self.assertEqual(len(selected["trials"] & selected["casts"]),
                                 1 if case in ("common-500","natural-250") else 0)
                self.assertEqual(len(selected["rest"])+len(selected["peak"]),181)

    def test_retries_and_growth(self):
        data=self.data
        group=self.reduce(data)
        self.assertEqual([(r["tick"],r["call"]) for r in data["calls"] if r["call"]!="0"],[("20","1")])
        total, = [r for r in group["account"] if r["group"]=="all" and r["dimension"]=="total"]
        self.assertEqual(total["requests"],sum(int(r["requests"]) for r in data["calls"]))
        self.assertEqual(total["bytes"],sum(int(r["bytes"]) for r in data["calls"]))
        self.assertGreater(total["growth_bytes"],0)
        self.assertEqual(total["requests"],total["alloc"]+total["grow"])

    def test_threshold_must_hold_for_each_worker(self):
        x={"requests":10, "fit_requests":2}
        self.assertTrue(passes([x,x],"requests"))
        self.assertFalse(passes([x,dict(x,requests=11)],"requests"))
        self.assertFalse(passes([x,dict(x,requests=0)],"requests"))

    def test_legacy_epoch_or_state_change_rejected(self):
        for k in ("start","request","end","casts","starts","state","ter"):
            calls=[dict(self.data["calls"][0])]
            calls[0][k]="altered"
            with self.assertRaises(AssertionError):
                a.check(calls,self.control[self.key][:1])

    def test_missing_retry_or_duplicated_site_rejected(self):
        d=deepcopy(self.data)
        i=next(i for i,r in enumerate(d["calls"]) if r["call"]=="1")
        d["calls"].pop(i)
        with self.assertRaises(AssertionError):
            self.reduce(d)
        d=dict(self.data)
        d["sites"]=d["sites"]+d["sites"][:1]
        with self.assertRaises(AssertionError):
            self.reduce(d)

    def test_accounting_corruption_rejected(self):
        for table,k in (("sites","bytes"),("retained","before"),("attempts","n")):
            d=deepcopy(self.data)
            d[table][0][k]=str(int(d[table][0][k])+1)
            with self.assertRaises(AssertionError):
                self.reduce(d)

    def test_hash_preserves_order(self):
        calls=self.data["calls"]
        self.assertNotEqual(observed_digest(calls),observed_digest(calls[::-1]))

    def test_published_endpoints_and_net_gate(self):
        result=list(a.rows(a.HERE/"comparison.csv"))
        for w in a.WORKERS:
            peak=[r for r in result if r["group"]=="peak" and r["workers"]==w]
            total, = [r for r in peak if r["case"]=="combined"]
            self.assertEqual(len(peak),5)
            for key in ("requests","bytes"):
                self.assertLess(int(total["trial_"+key]),int(total["stock_"+key]))
                self.assertLessEqual(2*int(total["trial_field_"+key]),int(total["stock_field_"+key]))
                self.assertEqual(sum(int(r["stock_"+key]) for r in peak if r!=total),
                                 int(total["stock_"+key]))
                self.assertEqual(int(total["stock_"+key])-int(total["trial_"+key]),
                                 int(total["stock_fit_"+key])+int(total["other_delta_"+key]))


if __name__ == "__main__":
    unittest.main()
