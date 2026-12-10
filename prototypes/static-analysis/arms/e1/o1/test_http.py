import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "methods/e1"))
from http_match import predict


def pairs(url, routes, method="GET", client="fetch"):
    call = {"class": "outbound_call", "key": {"client": client}, "unit": 1,
            "attrs": {"method": method, "url_template": url, "target_route": "external"}}
    facts = [{"class": "route_handler", "key": {"method": m, "path": p}, "unit": i}
             for i, (m, p) in enumerate(routes)]
    return [p["route_unit"] for p in predict([call], facts)]


class Matcher(unittest.TestCase):
    def test_all_suffixes_and_exact(self):
        routes = [("GET", "/users/:uid"), ("GET", "/v2/users/:user"), ("POST", "/users/:id"),
                  ("GET", "/Users/:id"), ("GET", "/v2/users/:id/avatar")]
        self.assertEqual(pairs("https://other.example/users/${id}/", routes), [0, 1])
        self.assertEqual(pairs("users/{id}", routes, "unresolved", "axios"), [0, 1, 2])

    def test_single_segment_exact_only_and_whole_segment_equality(self):
        routes = [("GET", "/a"), ("GET", "/v1/a"), ("GET", "/prefix-a/b")]
        self.assertEqual(pairs("/a/", routes), [0])
        self.assertEqual(pairs("a/b", routes), [])
        self.assertEqual(pairs("/a?q=1", routes), [])

    def test_unknown_url_and_non_http_client(self):
        self.assertEqual(pairs("unresolved", [("GET", "/unresolved")]), [])
        self.assertEqual(pairs("/", [("unknown", "/")], client="sdk"), [])
        self.assertEqual(pairs("//example.test/", [("unknown", "/")]), [0])


if __name__ == "__main__":
    unittest.main()
