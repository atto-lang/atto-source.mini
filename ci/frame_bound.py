"""Bound synchronous stack for a closed Mini guest compiled by GCC."""
import re


def frame_sizes(rows):
    frames = {}
    for row in rows:
        source, size, kind = row.split("\t")
        name = source.rsplit(":", 1)[-1]
        if not name or name in frames or kind != "static" or not size.isdecimal():
            raise ValueError("duplicate or unbounded frame")
        frames[name] = int(size)
    if not frames:
        raise ValueError("missing stack report")
    return frames


def longest_chain(frames, edges, entry="atto_mini_eval"):
    calls = {name: set() for name in frames}
    for caller, callee in edges:
        if caller not in calls or callee not in calls:
            raise ValueError("unknown call edge")
        calls[caller].add(callee)
    visiting, depths = set(), {}

    def visit(name):
        if name in visiting or name not in frames:
            raise ValueError("cycle or missing entry")
        if name not in depths:
            visiting.add(name)
            depths[name] = frames[name] + max((visit(c) for c in calls[name]), default=0)
            visiting.remove(name)
        return depths[name]

    bound = visit(entry)
    if depths.keys() != frames.keys():
        raise ValueError("unreachable frame")
    return bound


def graph_bound(graph, rows, symbols):
    frames = frame_sizes(rows)
    lines = graph.splitlines()
    if not lines or lines[0] != 'graph: { title: "guest.c"' or lines[-1] != "}":
        raise ValueError("invalid GCC graph")
    nodes, edges = {}, []
    for line in lines[1:-1]:
        node = re.fullmatch(r'node: \{ title: "([^"]+)" label: "([^"]+)" \}', line)
        edge = re.fullmatch(r'edge: \{ sourcename: "([^"]+)" targetname: "([^"]+)" label: "[^"]*" \}', line)
        if node:
            key, label = node.groups()
            name, _, size = label.split("\\n")
            if key in nodes or key not in (name, "guest.c:"+name) or name not in frames:
                raise ValueError("unexpected function")
            if size != f"{frames[name]} bytes (static)":
                raise ValueError("inconsistent frame size")
            nodes[key] = name
        elif edge:
            edges.append(edge.groups())
        else:
            raise ValueError("unrecognized GCC graph record")
    if set(nodes.values()) != symbols or symbols != frames.keys() or len(nodes) != len(frames):
        raise ValueError("incomplete stack evidence")
    if any(a not in nodes or b not in nodes for a, b in edges):
        raise ValueError("missing call target")
    return longest_chain(frames, [(nodes[a], nodes[b]) for a,b in edges])
