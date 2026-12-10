"""Boundary fixtures for chain enumeration, positional joins and three-valued answers."""
import sys
import unittest
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[3] / "methods/e1"))
from kstitch import SegmentGraph, answer


def span(n, c=1, width=1):
    return dict(path="example.ts", sl=n, el=n, sc=c, ec=c+width)


def endpoint(n):
    return {"kind":"expression","span":span(n,3)}


def graph(pairs, rest=False):
    ds = [{"span":span(i,1,100), "parameters":[span(i,10)], "kind":"function",
           "decl_role":"implementation","qualified_name":f"f{i}"} for i in range(1,8)]
    es = [{"class":"call_edge","unit":span(src,20+j), "key":{"target":f"repo:example.ts#f{dst}"},
           "attrs":{"edge_scope":"same_file","arguments":[span(src,5),span(src,8)]}}
          for j,(src,dst) in enumerate(pairs)]
    return SegmentGraph(ds,es,lambda s:rest)


def plan(g,last=2):
    return g.plan(dict(candidate_id="sample",repo="sample",source=endpoint(1),sink=endpoint(last)))


class Stitch(unittest.TestCase):
    def test_bounds(self):
        g = graph([(1,2)]*20)
        self.assertEqual((len(g.chains(0,1)[0]),g.chains(0,1)[1]),(20,False))
        g = graph([(1,2)]*21)
        self.assertEqual((len(g.chains(0,1)[0]),g.chains(0,1)[1]),(20,True))
        g = graph([(1,3),(3,4),(4,5),(5,2),(1,2),(3,2)])
        chains, hit = g.chains(0,1)
        self.assertEqual([len(c) for c in chains],[1,2])
        self.assertTrue(hit)

    def test_graph_and_positional_arguments(self):
        p = plan(graph([(1,2)],rest=True))
        self.assertEqual(len(p["chains"]),2)
        # Extra actual maps to the whole rest parameter, so both share the tail.
        self.assertEqual(p["chains"][0][1],p["chains"][1][1])
        self.assertEqual(len(plan(graph([(1,2)]))["chains"]),1)
        self.assertEqual(len(plan(graph([]),1)["chains"][0]),1)
        self.assertEqual(plan(graph([]))["chains"],[])

    def test_answer(self):
        p = plan(graph([(1,2)]))
        a,b = p["chains"][0]
        rows = {a:dict(outcome="unknown",unknown_reason="bound_hit",paths=[],prefilter_hits=0),
                b:dict(outcome="not_confirmed",paths=[],prefilter_hits=0)}
        candidate = {"candidate_id":"sample"}
        self.assertEqual(answer(candidate,p,rows)["unknown_reason"],"bound_hit")
        for k in rows:
            rows[k] = dict(outcome="confirmed",paths=[[1],[2]],prefilter_hits=2)
        self.assertEqual(answer(candidate,p,rows)["paths"],[[1,1],[1,2],[2,1],[2,2]])


if __name__ == "__main__":
    unittest.main()
