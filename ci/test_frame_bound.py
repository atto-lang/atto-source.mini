import unittest
from frame_bound import graph_bound, longest_chain


class StackTests(unittest.TestCase):
    def test_deepest_path_only(self):
        frames = dict(root=32, left=64, right=48, child=16)
        edges = [("root","left"), ("root","right"), ("right","child"), ("left","child")]
        self.assertEqual(longest_chain(frames, edges * 2, "root"), 112)

    def test_invalid_paths(self):
        for edges in [[], [("a","b"),("b","a")], [("a","x")], [("x","a")]]:
            with self.assertRaises(ValueError):
                longest_chain({"a": 32, "b": 8}, edges, "a")

    def test_frame_evidence(self):
        graph = r'''graph: { title: "guest.c"
node: { title: "guest.c:f" label: "f\nguest.c:1:1\n8 bytes (static)" }
node: { title: "atto_mini_eval" label: "atto_mini_eval\nguest.c:2:1\n16 bytes (static)" }
edge: { sourcename: "atto_mini_eval" targetname: "guest.c:f" label: "guest.c:2:22" }
}'''
        rows = ["guest.c:1:1:f\t8\tstatic", "guest.c:2:1:atto_mini_eval\t16\tstatic"]
        symbols = {"f", "atto_mini_eval"}
        self.assertEqual(graph_bound(graph, rows, symbols), 24)
        for bad in (graph.replace("8 bytes","4 bytes"), graph.replace("static","dynamic"),
                    graph.replace('targetname: "guest.c:f"', 'targetname: "unknown"'),
                    graph.split("edge:")[0]+"}", graph[:-1]):
            with self.assertRaises(ValueError):
                graph_bound(bad, rows, symbols)
        for incomplete in (rows[:1], rows + rows):
            with self.assertRaises(ValueError):
                graph_bound(graph, incomplete, symbols)


if __name__ == "__main__":
    unittest.main()
